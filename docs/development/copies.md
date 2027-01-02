# Copies that stay

Blocks that look copied and are right as they are, each with its reason. `npm run check:copies` reads this table, and every code review reads what that check lists. What counts as a copy, and what to do about one, is in [working.md](working.md).

A row covers as many blocks of its two files as it says. A good reason says why one owner would be wrong: a test that must spell out its cases, or two formats that only look alike and will change apart. "Small" and "for now" are no reasons.

| File | File | Blocks | Why both are right |
|---|---|---|---|
| `crates/core/examples/export_contracts.rs` | `crates/core/examples/export_contracts.rs` | 5 | One list, and every line names another type. Only without the names one part of it looks like the next. Nothing in it does anything twice. |
