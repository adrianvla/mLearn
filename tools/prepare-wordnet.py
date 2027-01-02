"""Pinned public WordNet 3.0 → a generic indexed resource. No private media input."""
from pathlib import Path
import hashlib, tarfile, sqlite3, json
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from typing import Final

root=Path(__file__).resolve().parent.parent
url='https://wordnetcode.princeton.edu/3.0/WordNet-3.0.tar.gz'
expected='640db279c949a88f61f851dd54ebbb22d003f8b90b85267042ef85a3781d3a52'
archive_size: Final = 11537239
# Official pkgsrc distribution endpoints, verified against the upstream gzip pin.
sources: Final = (
    'https://cdn.netbsd.org/pub/pkgsrc/distfiles/WordNet-3.0.tar.gz',
    'https://ftp.netbsd.org/pub/pkgsrc/distfiles/WordNet-3.0.tar.gz',
    url,
)
request_seconds: Final = 120


def verified_archive(path: Path) -> bool:
    """Accept only the exact pinned upstream archive, including cached copies."""
    return (path.stat().st_size == archive_size
            and hashlib.sha256(path.read_bytes()).hexdigest() == expected)


# WordNet counts how often each sense was tagged in SemCor. 186 of its texts have a tag on every noun,
# verb, adjective and adverb, and 166 more only on verbs (https://www.cs.cmu.edu/~nschneid/sem-corpora.html).
# Each text is a sample of the Brown Corpus, which has 1,014,000 words in 500 samples
# (https://aclanthology.org/H93-1061.pdf). So the words of the texts, tagged or not, are about:
words_of_a_text: Final = 1_014_000 / 500
all_tagged: Final = 186 * words_of_a_text
verbs_tagged: Final = (186 + 166) * words_of_a_text
# One sense of each of these also stands for every name of a person, a group or a place. How often the
# word itself is met is therefore not known.
stand_for_names: Final = {'person', 'group', 'location'}


def frequencies(cntlist: str) -> dict[str, float]:
    """How often each word is met, in times per million words of running text."""
    found: dict[str, float] = {}
    for line in cntlist.splitlines():
        count, key, _ = line.split()
        lemma, sense = key.split('%')
        if lemma not in stand_for_names:
            words = verbs_tagged if sense[0] == '2' else all_tagged
            found[lemma] = found.get(lemma, 0) + int(count) * 1_000_000 / words
    return {lemma: float(f'{value:.3g}') for lemma, value in found.items()}


def acquire_archive(archive: Path, existing: Path, offline: bool) -> None:
    """Stage each source beside the cache and publish only verified bytes."""
    archive.parent.mkdir(parents=True, exist_ok=True)
    if archive.exists():
        if verified_archive(archive):
            return
        print(f'WordNet cache rejected: {archive} (expected SHA256 {expected})', file=sys.stderr)
    with TemporaryDirectory(prefix='.wordnet-source-', dir=archive.parent) as directory:
        part = Path(directory) / archive.name
        if existing.exists():
            shutil.copyfile(existing, part)
            if verified_archive(part):
                part.replace(archive)
                return
            print(f'WordNet source rejected: {existing} (expected SHA256 {expected})', file=sys.stderr)
        if offline:
            raise SystemExit('Verified WordNet source missing: run npm run prepare:language-data once, then retry offline')
        for source in sources:
            print(f'WordNet acquiring: {source} (10s connect, {request_seconds}s transfer limit)', file=sys.stderr)
            try:
                # curl bounds the whole transfer (not just individual socket reads).
                # Built-in sources are HTTPS; redirects cannot downgrade to HTTP.
                subprocess.run(
                    ['curl', '--disable', '--fail', '--location', '--silent', '--show-error',
                     '--proto', '=http,https', '--proto-redir', '=https', '--max-redirs', '3',
                     '--connect-timeout', '10', '--max-time', str(request_seconds),
                     '--max-filesize', str(archive_size), '--output', str(part), source],
                    check=True, capture_output=True, text=True, timeout=request_seconds + 5,
                )
            except subprocess.CalledProcessError as error:
                print(f'WordNet source failed: {source}: {error.stderr.strip()}', file=sys.stderr)
                continue
            except subprocess.TimeoutExpired:
                print(f'WordNet source failed: {source}: exceeded {request_seconds + 5}s process limit', file=sys.stderr)
                continue
            except OSError as error:
                raise SystemExit(f'Cannot run curl for WordNet acquisition: {error}') from error
            if not verified_archive(part):
                print(f'WordNet source rejected: {source}: size={part.stat().st_size}, '
                      f'SHA256={hashlib.sha256(part.read_bytes()).hexdigest()}, expected={expected}',
                      file=sys.stderr)
                continue
            part.replace(archive)
            print(f'WordNet source verified: {source} ({archive_size} bytes, SHA256 {expected})', file=sys.stderr)
            return
    raise SystemExit('All pinned WordNet sources failed; no archive was published')


if __name__ == '__main__':
 from wordnet_alike import written_alike
 from wordnet_glosses import places, split
 cache=root/'.mlearn/package-sources'
 archive=cache/'WordNet-3.0.tar.gz'
 acquire_archive(archive, root/'.mlearn/m01/WordNet-3.0.tar.gz', '--offline' in sys.argv)
 destination=root/'target/wordnet/lexicon-v1.sqlite'; destination.parent.mkdir(parents=True,exist_ok=True)
 recipe=hashlib.sha256(b''.join(Path(__file__).with_name(name).read_bytes() for name in ('prepare-wordnet.py','wordnet_alike.py','wordnet_glosses.py','alike.py'))+(root/'language-plugins/english/WordNet-LICENSE.txt').read_bytes()).hexdigest()
 receipt=destination.with_suffix('.recipe.json')
 if destination.exists() and receipt.exists():
  saved=json.loads(receipt.read_text())
  if saved.get('recipe')==recipe and saved.get('sha256')==hashlib.sha256(destination.read_bytes()).hexdigest():
   print('Using verified pinned WordNet resource'); raise SystemExit()
 temporary=destination.with_suffix('.part'); temporary.unlink(missing_ok=True)
 db=sqlite3.connect(temporary)
 db.execute('CREATE TABLE resource_entries(key TEXT PRIMARY KEY,value BLOB NOT NULL) WITHOUT ROWID')
 lemmas={}; count=0
 # Words of one family, such as "promise" and "promising": WordNet names the pairs in either synset.
 written={}; pointers_of=[]; family={}
 # WordNet's index files list each lemma's synsets most-frequent first and count tagged senses;
 # analysis consumers treat the first target as the nearby meaning, so keep that order.
 rank={}; tagged={}
 with tarfile.open(archive) as tar:
  for pos in ['noun','verb','adj','adv']:
   for line in tar.extractfile('WordNet-3.0/dict/index.'+pos).read().decode().splitlines():
    if not line or line[0]==' ': continue
    fields=line.split(); lemma=fields[0]; synsets=int(fields[2]); pointers=int(fields[3])
    tagged[(lemma,pos)]=int(fields[5+pointers])
    for index,offset in enumerate(fields[6+pointers:6+pointers+synsets]): rank[(lemma,pos,offset)]=index
  # Forms that no rule gives, such as "went". A word is marked in an example in each of its forms.
  irregular={}
  for pos in ['noun','verb','adj','adv']:
   for line in tar.extractfile('WordNet-3.0/dict/'+pos+'.exc').read().decode().splitlines():
    form,*bases=line.split()
    for base in bases: irregular.setdefault(base,set()).add(form)
  for pos in ['noun','verb','adj','adv']:
   for line in tar.extractfile('WordNet-3.0/dict/data.'+pos).read().decode().splitlines():
    if not line or not line[0].isdigit(): continue
    data,definition=line.split('|',1); fields=data.split(); offset,_,tag,n=fields[:4]
    words=[fields[4+i*2].replace('(a)','').replace('(p)','').replace('(ip)','') for i in range(int(n,16))]
    synset=(pos,offset); written[synset]=[word.lower() for word in words]
    start=4+int(n,16)*2
    for at in range(start+1,start+1+int(fields[start])*4,4):
     symbol,other,kind,ends=fields[at:at+4]
     if symbol in ('+','\\','<') and ends!='0000': pointers_of.append((synset,int(ends[:2],16)-1,({'n':'noun','v':'verb','a':'adj','s':'adj','r':'adv'}[kind],other),int(ends[2:],16)-1))
    means,examples,remarks=split(definition)
    value={'pos':pos,'means':means,'words':words}
    if remarks: value['notes']=remarks
    # WordNet gives its examples to all words of a meaning. One belongs to the words that stand in it.
    shown=[({'text':example,**({'means':explained} if explained else {}),**({'by':by} if by else {})},{word:found for word in words if (found:=places(word,example,irregular))}) for example,explained,by in examples]
    shown=[{**example,'at':at} for example,at in shown if at]
    if shown: value['examples']=shown
    db.execute('INSERT INTO resource_entries VALUES(?,?)',('sense/'+tag+':'+offset,json.dumps(value,separators=(',',':')).encode()))
    for word in words:
     target=f'wn30:{tag}:{offset}:{word}'
     lemmas.setdefault(word.lower(),[]).append((target,pos,offset)); count+=1
   for line in tar.extractfile('WordNet-3.0/dict/'+pos+'.exc').read().decode().splitlines():
    values=line.split()
    for base in values[1:]: family.setdefault(values[0],set()).add(base); family.setdefault(base,set()).add(values[0])
    key='exception/'+pos+'/'+values[0]
    previous=db.execute('SELECT value FROM resource_entries WHERE key=?',(key,)).fetchone()
    merged=list(dict.fromkeys((json.loads(previous[0]) if previous else [])+values[1:]))
    db.execute('INSERT OR REPLACE INTO resource_entries VALUES(?,?)',(key,json.dumps(merged,separators=(',',':')).encode()))
  per_million=frequencies(tar.extractfile('WordNet-3.0/dict/cntlist').read().decode())
  db.executemany('INSERT INTO resource_entries VALUES(?,?)',[('frequency/'+lemma,json.dumps(value).encode()) for lemma,value in per_million.items() if lemma in lemmas])
  for synset,word,other,other_word in pointers_of:
   pair=(written[synset][word],written[other][other_word])
   for one,relative in (pair,pair[::-1]): family.setdefault(one,set()).add(relative)
  # A word that is only ever a name is not taken for a common word.
  common={lemma:value for lemma,value in per_million.items() if any(not target.split(':',3)[3][0].isupper() for target,_,_ in lemmas.get(lemma,[]))}
  meanings={lemma:{(pos,offset) for _,pos,offset in lemmas[lemma]} for lemma in common}
  db.executemany('INSERT INTO resource_entries VALUES(?,?)',[('alike/'+lemma,json.dumps(others,separators=(',',':')).encode()) for lemma,others in written_alike(common,meanings,family).items()])
  for lemma,entries in sorted(lemmas.items()):
   ordered=sorted(entries,key=lambda entry:(-tagged.get((lemma,entry[1]),0),['noun','verb','adj','adv'].index(entry[1]),rank.get((lemma,entry[1],entry[2]),1<<30)))
   db.execute('INSERT INTO resource_entries VALUES(?,?)',('lemma/'+lemma,json.dumps(list(dict.fromkeys(target for target,_,_ in ordered)),separators=(',',':')).encode()))
  db.execute('INSERT INTO resource_entries VALUES(?,?)',('metadata',json.dumps({'schemaVersion':1,'source':url,'sha256':expected,'entries':count,'lemmas':len(lemmas),'license':(root/'language-plugins/english/WordNet-LICENSE.txt').read_text()}).encode()))
 db.commit(); db.execute('VACUUM'); db.close(); temporary.rename(destination)
 receipt.write_text(json.dumps({'recipe':recipe,'sha256':hashlib.sha256(destination.read_bytes()).hexdigest()}))
 print(f'WordNet: {count} lexical senses, {len(lemmas)} lemmas, {destination.stat().st_size} bytes')
