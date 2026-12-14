Sanitized v2 profile copy (mlearn-ts 39c83e89 layout) for exchange import tests. Never a live profile.
`knowledge-history.sqlite3` follows the v2 journal schema (`rows` of one JSON event, keyed `<language>:<sha256 of the word>`); words and events are synthetic.
The entries exercise a claim naming one dictionary target, an ambiguous claim, an inferred status, a `learning` claim with no v3 equivalent, a hash-only `knownUntracked` entry, and an ignored word. Multiple rows for one card answer and an Undo tombstone must not inflate its past review count.
The pre-SQLite JSON journal shape also carries a scheduler row for an attempt already in SQLite: its card-level values take precedence over the per-capability rating rows, without counting the answer twice.
