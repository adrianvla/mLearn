"""WordNet writes what a word means, example sentences and remarks into one line:

    at or in or to any place; "you can find this food anywhere"; (`anyplace' is used informally for `anywhere')

This takes them apart, and finds a word in an example in each of its forms."""
import re

EXAMPLE = re.compile(r'^"(?P<text>[^"]+)"\s*[;,.]?\s*(?:[-–—]+\s*|(?:by|from) )?(?P<rest>.*)$')
NAME = re.compile(r"^[A-Z][\w.'’&,-]*(?: [\w.'’&,-]+){0,5}$")
# "As in the phrase" and the like: what is quoted then belongs to the sentence.
QUOTES = re.compile(r"(?:\b(?:as|in|phrase|expression|of)|\bg\.,?|\([^()]*|^\([^()]*\))$")
QUOTED = re.compile(r"`+([^`']+)'+")


def signs(text):
    """`to' as it is printed: ‘to’."""
    return QUOTED.sub(r'‘\1’', text)


def parts(line):
    """The line cut at each semicolon that is neither in brackets nor in quotation marks."""
    found, start, quoted, depth = [], 0, False, 0
    for at, letter in enumerate(line):
        if letter == '"':
            quoted = not quoted
        elif not quoted and letter in '([':
            depth += 1
        elif not quoted and letter in ')]':
            depth = max(0, depth - 1)
        elif letter == ';' and not quoted and not depth:
            found.append(line[start:at])
            start = at + 1
    found.append(line[start:])
    return [part.strip() for part in found if part.strip()]


def apart(line):
    """Some examples follow a colon, a comma or nothing, where all others follow a semicolon."""
    means, mark, rest = line.partition('"')
    means = means.rstrip()
    if not mark or not means or means.endswith(';') or QUOTES.search(means):
        return line
    return f'{means.rstrip(" :,")}; "{rest}'


def mended(line):
    """Twenty lines lack a quotation mark. A part that has one is an example from there to its end."""
    line = re.sub(r'(?<=\w)"(?=(?:m|s|re|ll|ve|d|t) )', "'", line)
    if line.count('"') % 2 == 0:
        return line
    if line.count('"') == 1:
        means, cut, example = line.replace('"', '').rpartition(';')
        return f'{means}; "{example.strip()}"' if cut else example
    pieces = []
    for piece in re.split(r';\s*(?=")|(?<=");\s*', line):
        if '"' not in piece:
            pieces.append(piece.strip().rstrip(';'))
        pieces += ['"' + text.strip(' ;') + '"' for text in piece.split('"') if '"' in piece and text.strip(' ;')]
    return '; '.join(pieces)


def split(line):
    """(what it means, [(example, what it means or None, who said it or None)], [remark])"""
    means, examples, remarks = [], [], []
    for part in parts(re.sub(r';(?=")|(?<=\S) ;', '; ', apart(mended(line.strip())))):
        inside = re.match(r'^(\([^()]*\)) ("[^"]*")$', part) if examples else None
        if inside:
            remarks.append(signs(inside[1]))
            part = inside[2]
        found = EXAMPLE.match(part)
        if found:
            rest = found['rest'].strip(' -–—.;,"')
            by = rest if NAME.match(rest) else None
            explained = rest[len('means '):] if rest.startswith('means ') else None
            examples.append((signs(found['text'].strip()), explained, by))
            if rest and not by and not explained:
                examples.append((signs(re.sub(r'^or "?', '', rest)), None, None))
        else:
            (remarks if examples else means).append(signs(part))
    if not means and examples:
        raise ValueError('An example without a meaning: ' + line)
    return '; '.join(means), examples, [remark.removeprefix('(').removesuffix(')') if remark.startswith('(') and remark.endswith(')') else remark for remark in remarks]


def _inflected(word, irregular):
    end = word[-1]
    forms = {word, *irregular.get(word, ())} | {word + ending for ending in ('s', 'es', 'd', 'ed', 'ing', 'r', 'er', 'st', 'est', "'s")}
    forms |= {word + end + ending for ending in ('ed', 'ing', 'er', 'est')} if end not in 'aeiouwxy' else set()
    if end == 'e':
        forms.add(word[:-1] + 'ing')
    if end == 'y':
        forms |= {word[:-1] + ending for ending in ('ies', 'ied', 'ier', 'iest')}
    return forms


def places(word, example, irregular):
    """Where the word stands in the example, as places in its UTF-8 bytes."""
    words = word.lower().replace('_', ' ').split(' ')
    forms = {' '.join(words[:at] + [form] + words[at + 1:]) for at in {0, len(words) - 1} for form in _inflected(words[at], irregular)}
    forms |= {form.replace('_', ' ') for form in irregular.get(word.lower(), ())}
    any_form = '|'.join(sorted(map(re.escape, forms), key=len, reverse=True))
    size = lambda end: len(example[:end].encode())
    return [[size(found.start()), size(found.end())] for found in re.finditer(r"(?<![\w'-])(?:" + any_form + r')(?![\w-])', example, re.IGNORECASE)]
