use clap::{Args, Parser, Subcommand};
use mlearn_class_list::{
    Result,
    curriculum::{Curriculum, Frame, Origin},
    language::Host,
    layout::{HowToLayOut, lay_out},
    matching::{Matcher, Reason, State},
    pack::{Notation, Pack},
    school,
    staged::Staged,
    table::{self, HowToRead, MAX_FILE},
};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

/// Turns the word list of a class into a curriculum.
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Reads a list and finds its words.
    Read(Box<ReadList>),
    /// Keeps what the teacher says about one line.
    Decide(Decide),
}

#[derive(Args)]
struct ReadList {
    /// A file in CSV, TSV, .xlsx or plain lines; - reads pasted lines.
    list: PathBuf,
    /// Where the curriculum goes.
    #[arg(long)]
    out: PathBuf,
    /// The curriculum from an earlier reading. The teacher's decisions in it are kept.
    #[arg(long)]
    previous: Option<PathBuf>,

    /// plugin.json of the language package.
    #[arg(long, help_heading = "Language")]
    manifest: PathBuf,
    /// The built package.
    #[arg(long, help_heading = "Language")]
    module: PathBuf,
    /// A file of the package, as NAME=PATH.
    #[arg(long = "resource", value_parser = named, help_heading = "Language")]
    resources: Vec<(String, PathBuf)>,
    /// The dictionary pack in the language of the list, as NAME=PATH.
    #[arg(long, value_parser = named, help_heading = "Language")]
    pack: Option<(String, PathBuf)>,
    /// How meanings are written in that language (JSON, see notation/).
    #[arg(long, help_heading = "Language")]
    notation: Option<PathBuf>,

    /// Such as utf-8, utf-16le or windows-1252.
    #[arg(long, help_heading = "If something was assumed wrongly")]
    encoding: Option<String>,
    /// One of: tab ; | = : - , none
    #[arg(
        long,
        allow_hyphen_values = true,
        help_heading = "If something was assumed wrongly"
    )]
    separator: Option<String>,
    /// The name of the sheet in an .xlsx file.
    #[arg(long, help_heading = "If something was assumed wrongly")]
    sheet: Option<String>,
    #[arg(long, help_heading = "If something was assumed wrongly")]
    word_column: Option<usize>,
    #[arg(long, help_heading = "If something was assumed wrongly")]
    meaning_column: Option<usize>,
    /// Columns with articles or forms; 0 for none.
    #[arg(
        long,
        value_delimiter = ',',
        help_heading = "If something was assumed wrongly"
    )]
    form_columns: Option<Vec<usize>>,
    /// The line with the names of the columns; 0 if there is none.
    #[arg(long, help_heading = "If something was assumed wrongly")]
    header_line: Option<usize>,
    /// Lines that begin a chapter.
    #[arg(
        long,
        value_delimiter = ',',
        help_heading = "If something was assumed wrongly"
    )]
    chapter_lines: Vec<usize>,
    /// Lines that are words and no chapters.
    #[arg(
        long,
        value_delimiter = ',',
        help_heading = "If something was assumed wrongly"
    )]
    word_lines: Vec<usize>,
    /// The year of dates that are written without one.
    #[arg(long, help_heading = "If something was assumed wrongly")]
    year: Option<u16>,

    /// The name of the school's layer, such as ch.example.2a.
    #[arg(long, help_heading = "Own words")]
    school: Option<String>,
    /// Writes the own words and meanings as a dictionary pack.
    #[arg(
        long,
        requires = "school",
        requires = "pack",
        help_heading = "Own words"
    )]
    school_pack: Option<PathBuf>,
    /// What learners see as the name of that pack.
    #[arg(long, default_value = "Class list", help_heading = "Own words")]
    school_name: String,
    #[arg(
        long,
        default_value = "LicenseRef-School-List",
        help_heading = "Own words"
    )]
    school_license: String,
}

#[derive(Args)]
struct Decide {
    curriculum: PathBuf,
    /// The id of the entry.
    entry: String,
    /// The number of a candidate, from 1.
    #[arg(long, group = "choice")]
    candidate: Option<usize>,
    /// Any item of the package.
    #[arg(long, group = "choice")]
    item: Option<String>,
    /// The name of one of its meanings.
    #[arg(long, requires = "item")]
    meaning: Option<String>,
    /// A word of the school's own.
    #[arg(long, group = "choice")]
    own: bool,
}

fn named(text: &str) -> std::result::Result<(String, PathBuf), String> {
    let (name, path) = text.split_once('=').ok_or("write it as NAME=PATH")?;
    Ok((name.into(), path.into()))
}

fn cannot(path: &Path) -> String {
    format!("{} cannot be read.", path.display())
}

fn bytes(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let read = if path == Path::new("-") {
        std::io::stdin().take(MAX_FILE + 1).read_to_end(&mut bytes)
    } else {
        let file = std::fs::File::open(path).map_err(|_| cannot(path))?;
        file.take(MAX_FILE + 1).read_to_end(&mut bytes)
    };
    read.map_err(|_| cannot(path))?;
    Ok(bytes)
}

fn curriculum(path: &Path) -> Result<Curriculum> {
    let text = std::fs::read_to_string(path).map_err(|_| cannot(path))?;
    Curriculum::parse(&text)
}

fn read(args: &ReadList) -> Result<()> {
    if let Some(school) = &args.school {
        school::check_id(school)?;
    }
    if args.school_pack.as_ref() == Some(&args.out) {
        return Err("The curriculum and the pack of the school need two files.".into());
    }
    let bytes = bytes(&args.list)?;
    let how = HowToRead {
        encoding: args.encoding.clone(),
        separator: args.separator.clone(),
        sheet: args.sheet.clone(),
    };
    let table = table::table(&bytes, &how)?;
    let previous = args.previous.as_deref().map(curriculum).transpose()?;
    let notation = match &args.notation {
        Some(path) => {
            let text = std::fs::read(path).map_err(|_| cannot(path))?;
            serde_json::from_slice(&text).map_err(|_| cannot(path))?
        }
        None => Notation::default(),
    };
    let mut files: BTreeMap<_, _> = args.resources.iter().cloned().collect();
    files.extend(args.pack.clone());
    let host = Host::open(&args.manifest, &args.module, &files)?;
    let pack = args
        .pack
        .as_ref()
        .map(|(_, path)| Pack::open(path, notation))
        .transpose()?;
    if let Some(pack) = &pack
        && (pack.words.package != host.package || pack.language != host.language())
    {
        return Err("The dictionary pack belongs to another language package.".into());
    }
    let matcher = Matcher::new(&host, pack.as_ref());
    let layout = HowToLayOut {
        word_column: args.word_column,
        meaning_column: args.meaning_column,
        form_columns: args.form_columns.clone(),
        header_line: args.header_line,
        chapter_lines: args.chapter_lines.clone(),
        word_lines: args.word_lines.clone(),
        year: args.year,
    };
    let laid = lay_out(table, &matcher, &layout)?;
    let file = args
        .list
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let frame = Frame {
        language: host.language().to_owned(),
        package: Origin {
            id: host.package.clone(),
            version: host.version.clone(),
        },
        pack: pack.as_ref().map(|pack| Origin {
            id: pack.id.clone(),
            version: pack.version.clone(),
        }),
        school: args.school.clone(),
        file,
        sha256: format!("{:x}", Sha256::digest(&bytes)),
    };
    let list = Curriculum::build(frame, laid, &matcher, previous.as_ref())?;
    let mut staged = Staged::default();
    staged.add(&args.out, |part| write(part, &list))?;
    let own = match (&args.school_pack, &pack) {
        (Some(path), Some(pack)) => {
            let about = school::About {
                name: &args.school_name,
                license: &args.school_license,
            };
            Some(staged.add(path, |part| school::write(part, &list, pack, &about))?)
        }
        _ => None,
    };
    staged.finish()?;
    report(&list, own).map_err(|error| error.to_string())
}

fn write(path: &Path, list: &Curriculum) -> Result<()> {
    std::fs::write(path, list.json()).map_err(|_| "The curriculum cannot be written.".into())
}

fn report(list: &Curriculum, own: Option<usize>) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    for assumed in &list.assumed {
        writeln!(out, "Assumed: {assumed}")?;
    }
    if list.pack.is_none() {
        writeln!(
            out,
            "No dictionary in the language of the list: the meanings beside the words were not compared."
        )?;
    }
    for entry in list.entries().filter(|entry| entry.state != State::Certain) {
        let line = list.source.lines[&entry.id];
        let state = if entry.state == State::Unsure {
            "unsure"
        } else {
            "not found"
        };
        writeln!(
            out,
            "\nLine {line}, {state} [{}]: {} | {}",
            entry.id, entry.word, entry.meaning
        )?;
        writeln!(out, "  {}", entry.reason.text())?;
        for (at, candidate) in entry.candidates.iter().enumerate() {
            writeln!(out, "  {}. {}", at + 1, candidate.shown)?;
        }
    }
    let count = |state| list.entries().filter(|entry| entry.state == state).count();
    let of_list = list
        .entries()
        .filter(|e| e.state == State::Certain && e.has_own_meaning())
        .count();
    writeln!(
        out,
        "\n{} certain ({of_list} of them with the meaning of the list), {} unsure, {} not found.",
        count(State::Certain),
        count(State::Unsure),
        count(State::NotFound)
    )?;
    if list.pack.is_some() && list.entries().any(|e| e.reason == Reason::OnlyWord) {
        writeln!(
            out,
            "With the meaning of the list: the dictionary has this meaning at no other word, or at one that shares a meaning with this word. It cannot say whether the meaning is right."
        )?;
    }
    if list.entries().any(|e| e.reason == Reason::Phrase) {
        writeln!(
            out,
            "Phrases are not in the dictionary: they point at no word."
        )?;
    }
    if let Some(own) = own {
        writeln!(out, "The pack of the school has {own} words.")?;
    }
    Ok(())
}

fn decide(args: &Decide) -> Result<()> {
    let mut list = curriculum(&args.curriculum)?;
    let choice = match (args.candidate, &args.item) {
        (Some(number), _) => {
            let entry = list.entries().find(|entry| entry.id == args.entry);
            let candidates = entry.map_or(&[][..], |entry| &entry.candidates);
            let chosen = number.checked_sub(1).and_then(|at| candidates.get(at));
            let chosen = chosen.ok_or("This entry has no candidate with that number.")?;
            Some((chosen.item.clone(), chosen.meaning.clone()))
        }
        (None, Some(item)) => Some((item.clone(), args.meaning.clone())),
        (None, None) if args.own => None,
        _ => return Err("Say --candidate, --item or --own.".into()),
    };
    list.decide(&args.entry, choice)?;
    let mut staged = Staged::default();
    staged.add(&args.curriculum, |part| write(part, &list))?;
    staged.finish()
}

fn main() -> ExitCode {
    let done = match Cli::parse().command {
        Command::Read(args) => read(&args),
        Command::Decide(args) => decide(&args),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(sentence) => {
            eprintln!("{sentence}");
            ExitCode::FAILURE
        }
    }
}
