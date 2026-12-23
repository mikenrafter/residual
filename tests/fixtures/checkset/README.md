# Checkset interoperability fixture

`syntax-error.json` is unedited stdout from `checkset change-cost --repo TEMP --base BASE --head HEAD`, produced by checkset commit `005f6504417bfa5bf560c529d37e40d5b6a1ca87`. The temporary Git repository first committed `app.py` containing `def fine():\n    pass\n`, then committed `broken.py` containing `def broken(:\n`. Fixture author and committer dates were 2026-01-01T00:00:00Z. The recorded temporary repo path is provenance from generation, not a runtime dependency.

This fixture measures one changed file, one module, unknown signatures because parsing failed, and one unowned file. Its resolved base/head remain the actual generation commits. Contract tests use an acknowledged forced import into their unrelated ledger fixture; revision validation has separate tests.

For an optional live producer run: `CHECKSET_BIN=/path/to/checkset cargo test --test probes real_checkset_report_imports_with_parse_failures -- --ignored --nocapture`. The live test is ignored by default.
