# Test corpus

Song files used by the format and playback tests (EXECUTION_PLAN.md, Phase 1 and 2).

| Folder | In git? | What |
|---|---|---|
| `tests/corpus/` (this folder, except below) | yes | Modules we may redistribute, each listed in `PROVENANCE.toml` |
| `tests/corpus/openmpt/` | no | OpenMPT's 81 XM player tests, downloaded by `scripts/fetch-openmpt-tests.sh` |
| `tests/corpus/private/` | no | Your own local collection; tests use it when present |

## Rules

- **Commit a module only if its licence allows redistribution,** and add its `[[module]]` entry to `PROVENANCE.toml` in the same pull request (D7).
- **Anything else goes in `private/`**, which git ignores.
- **The OpenMPT tests are never committed**, because OpenMPT doesn't state a licence for them. `openmpt-xm.sha256` pins each file's checksum, so the fetch script fails if one changes upstream. Review the change before updating the checksum.

## Getting the OpenMPT tests

```bash
scripts/fetch-openmpt-tests.sh
```

It needs `bash` and `curl`, downloads about 15 MB once, and skips files it already has.
