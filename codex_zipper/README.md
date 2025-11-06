# codex_zipper

`codex_zipper` zips the current working directory into a timestamped archive while skipping build artifacts, `.git`, and lockfiles.

## Usage

```bash
cargo run --bin codex_zipper
```

The command prints the absolute path to the generated `workspace_<timestamp>.zip` file.

### Exporting from constrained environments

If you do not have shell file transfer support (for example on a mobile client), stream the archive as base64:

```bash
cargo run --bin codex_zipper -- --emit-base64 > workspace.b64
```

The first line of output contains the archive path and the remaining lines contain the base64 payload. Decode it locally with:

```bash
base64 -d workspace.b64 > workspace.zip
```

You can then unzip `workspace.zip` on your host machine.
