# mesher templates

Starting points for [mesher](https://mesher.sh), written in Rust with the
SDKs from [meshersh/mesher-sdks](https://github.com/meshersh/mesher-sdks),
on crates.io as [`mesher-sdk`](https://crates.io/crates/mesher-sdk) and
[`mesher-intake-sdk`](https://crates.io/crates/mesher-intake-sdk):

- **A connector** (the repository root): a WebAssembly component that
  mesher serves as an MCP server and a CLI. Once it is pushed and tagged,
  anyone can install it from mesher's **Discover** tab.
- **An intake** ([`intake/`](intake)): a WebAssembly command that turns a webhook
  from an outside service into events, which a route sends to a tool. The
  same `.wasm` runs on mesher and [AgentRQ](https://agentrq.com). See
  [An intake](#an-intake).

The repository root holds one connector, `my-connector`: one tool, one
resource and one prompt, with no network. `examples/` has one example for
each kind of connector mesher supports. They build and test in CI, but are
never released or listed in the catalog.

## Quick start: a connector

1. **Use this template** (the green button on GitHub), or:

   ```sh
   gh repo create my-org/my-crm --public --template meshersh/mesher-templates --clone
   cd my-crm
   ```

2. **Name it.** The connector id is a lowercase letter, then up to 62
   lowercase letters, digits or `-`:

   ```sh
   name=my-crm
   sed -i "s/my-connector/$name/g" Cargo.toml manifest.json src/lib.rs
   cargo generate-lockfile
   ```

   Then set `title`, `description`, `instructions` and `icons` in
   `manifest.json`. A connector needs at least one `data:` icon: a PNG
   (16 to 1024 px a side, metadata stripped) or a plain SVG, at most 64 KiB.
   mesher does not fetch a component's `https:` icons. The public catalog
   lists only connectors that have `instructions`. File it: set `group` and `category`, one slug each from
   the [table](https://github.com/meshersh/mesher/blob/main/docs/manifest.md#groups-and-categories)
   (such as `sales-marketing` and `crm`), in `manifest.json` and in the
   root `mesher-manifest.json`, the index the catalog reads. A repository
   without that index is not listed.

3. **Write it.** Declare each tool in `manifest.json` and implement it in
   `src/lib.rs`. To start from an example that fits better, copy its
   `manifest.json` and `src/lib.rs` over the root ones. Every field is
   described in the
   [manifest reference](https://github.com/meshersh/mesher/blob/main/docs/manifest.md),
   and the
   [authoring guide](https://github.com/meshersh/mesher/blob/main/docs/authoring.md)
   walks through a whole connector.

4. **Check it.** You need Rust 1.100 or newer. rustup installs the pinned
   toolchain and the `wasm32-wasip2` target from `rust-toolchain.toml`.

   ```sh
   scripts/ci.sh                      # fmt, clippy, tests, wasm build, for every crate (intake/ too)
   mesher install target/wasm32-wasip2/release/my_crm.wasm
   mesher my-crm tools                # its tools
   mesher my-crm tools greet -b '{"name":"Ada"}'
   ```

   CI runs the same script on every push and pull request.
   `scripts/ci.sh licenses` (with `cargo-deny` installed) checks that every
   dependency has a licence [`deny.toml`](deny.toml) allows; the *Licence
   review* workflow runs it too. `scripts/ci.sh catalog` checks every
   manifest against the catalog's own rules, `icons` and `instructions`
   included (see [A workflow](#a-workflow)), and `intake/intake.json`.

5. **Publish it.** Add the catalog topic once, since "Use this template"
   doesn't copy topics:

   ```sh
   gh repo edit --add-topic mesher-connector
   ```

   Then bump `version` in `manifest.json` and tag it `<name>-v<version>`:

   ```sh
   git tag my-crm-v0.1.0 && git push origin my-crm-v0.1.0
   ```

   `.github/workflows/release.yml` tests and builds the connector, checks
   that the tag matches the manifest's name and version, and creates a
   release with `<name>.wasm`. Installs take that asset from the
   connector's newest `<name>-v<version>` release. Public
   repositories show on Discover › **Public** the next day (search results
   are cached until 01:00 UTC). Private ones show on Discover › **Private**
   for people whose GitHub account can see them.

You can drop `examples/` and `intake/` (with `mesher-intakes.json`) once you
don't need them: `scripts/ci.sh` checks whatever is there.

## An intake

[`intake/`](intake) is an intake, `my-intake`, for a deploy service's webhook:
it checks the `X-Signature-256` HMAC of the body against the registration's
webhook secret, and writes `deploy.succeeded` or `deploy.failed` for the
environments the registration watches, with a key against duplicates. Each
event's payload is the request's body as the service sent it, for the tools
and workflows the host's routes call to read and decide on. Replace the
request it reads and the events it writes with your service's.

An intake (called a hook before) is a `wasm32-wasip1` command a host runs for
each request, built on
[`mesher-intake-sdk`](https://docs.rs/mesher-intake-sdk).
It has no network, files or environment, 32 MiB of memory and 250 ms:

- `my-intake manifest` prints what it is: its name, version, icon, the inputs
  a registration gives it (at least one required secret, which it must
  check) and the events it writes.
- `my-intake handle` reads one request on stdin and prints whether it is
  genuine and the events it stands for.

`src/lib.rs` holds both as functions, tested on the host; `src/main.rs` is
the one line that runs them. The format is described in
[docs/INTAKES.md](https://github.com/meshersh/mesher/blob/main/docs/INTAKES.md).

1. **Name it.** The name is a lowercase letter, then up to 63 lowercase
   letters, digits or `-`; the manifest takes the package's:

   ```sh
   name=my-deploys
   sed -i "s/my-intake/$name/g; s/my_intake/${name//-/_}/g" intake/Cargo.toml intake/intake.json intake/src/*.rs intake/tests/*.rs
   (cd intake && cargo generate-lockfile)
   ```

   Swap `intake/icon.svg` for your service's.

2. **Check it.**

   ```sh
   scripts/ci.sh                      # intake/ is checked with the rest
   cargo build --release --target wasm32-wasip1 --manifest-path intake/Cargo.toml
   ```

   Run it once with a request on stdin (needs
   [wasmtime](https://wasmtime.dev)). `body` is the webhook's body in base64:

   ```sh
   body='{"id":"d-42","status":"failed","environment":"production"}'
   signature=$(printf %s "$body" | openssl dgst -sha256 -hmac s3cret -r | cut -d' ' -f1)
   printf '{"abiVersion":1,"registrationId":"r1","request":{"method":"POST","path":"/","headers":{"x-signature-256":["sha256=%s"]},"body":"%s"},"inputs":{"webhookSecret":"s3cret"},"now":"2027-01-01T00:00:00Z"}' \
     "$signature" "$(printf %s "$body" | base64 | tr -d '\n')" |
     wasmtime intake/target/wasm32-wasip1/release/my-deploys.wasm handle
   ```

3. **Add it.** Upload `intake/target/wasm32-wasip1/release/my-deploys.wasm` in
   mesher (**Intakes → Modules → Add module**) or AgentRQ, register it with its
   webhook secret, and give the service the registration's URL.

4. **Publish it.** The intakes catalog reads two files:

   - `mesher-intakes.json` at the root lists each intake's `intake.json`.
   - [`intake/intake.json`](intake/intake.json) is what the intake prints for
     `manifest`, with `icon` naming the file next to it, plus the `group` and
     `category` to file it under (one slug each from the
     [table](https://github.com/meshersh/mesher/blob/main/docs/manifest.md#groups-and-categories)).
     Keep it in step with `manifest()` in `src/lib.rs`: a test compares them.

   Add the catalog topic once:

   ```sh
   gh repo edit --add-topic mesher-intake
   ```

   Then bump `version` in both `intake/Cargo.toml` and `intake/intake.json`,
   and push an `intake-v<version>` tag:

   ```sh
   git tag intake-v0.1.0 && git push origin intake-v0.1.0
   ```

   `.github/workflows/release.yml` tests and builds the intake, checks the tag
   against the version, and creates the release the catalog installs from:
   `<name>-v<version>` (here `my-deploys-v0.1.0`), with `<name>.wasm` and
   `<name>.wasm.sha256`. Give the intake a name no connector in the
   repository has, so their releases don't clash. The catalog is rebuilt every
   day at 00:00 UTC, from public repositories with a licence it accepts.

   A mesher server from before hooks were renamed to intakes lists only
   intakes whose manifest file is named `hook.json`. To reach those servers
   too, rename `intake/intake.json` to `intake/hook.json`, and change the name
   in `mesher-intakes.json` and `intake/src/tests.rs`; newer servers read both.

For real intakes (GitHub, Jira and Sentry), see
[meshersh/mesher-intakes](https://github.com/meshersh/mesher-intakes); the
`generic` intake mesher has built in is in
[meshersh/mesher-sdks](https://github.com/meshersh/mesher-sdks/tree/main/hooks/generic).

## Examples

| Example | Kind | What it shows |
|---------|------|---------------|
| [root](manifest.json) | No network | Tools, a resource and a prompt; `instructions` and an icon for the catalog |
| [api-key](examples/api-key) | REST API with a key | `auth` with a `header` scheme; the host adds the key to every request to the allowlisted origin |
| [oauth2](examples/oauth2) | REST API with OAuth 2.0 | Sign-in with the authorization code grant (shaped like Gmail); the host stores and refreshes tokens |
| [workflow](examples/workflow) | Workflow | Steps that call other connectors' tools (the host makes the calls), with a retry and a fallback; no network of its own. `workflow.settings` read with `settings_as` and `setting_at`, and a `workflow.json` package with an example input |
| [files](examples/files) | Files on the host | `permissions.fs`: a directory of its own, mounted as `/data`, used through `std::fs` |
| [machine-tools](examples/machine-tools) | Machine tools | `permissions.commands`: `ffmpeg` as a command line and the `obscura` browser as an MCP server, through `mesher_sdk::machine` |
| [skills](examples/skills) | Agent Skills | `"skills": true` and `mesher_sdk::skills!`: a `SKILL.md` and its references served with the tools |
| [remote](examples/remote) | Remote MCP server | `remote-connector.json` that lists an existing MCP server (`https://mcp.agentrq.com/mcp`) with no code |
| [multi](examples/multi) | Several connectors in one repository | `mesher-manifest.json`, an index of two category indexes and a bundle |

Files and machine tools are off on a mesher server until its operator turns
them on (`MESHER_FS_ACCESS`, `MESHER_COMMANDS_ACCESS`), and each install
asks the user (`--allow-fs`, `--allow-commands`).

### A remote MCP server

To list a server that already exists, nothing is built. In a repository of
its own, put [`examples/remote/remote-connector.json`](examples/remote/remote-connector.json)
at the root with your server's `url`, `group`, `category` and `icons`
(1 to 8; an `https:` URL or a `data:` URI each, a PNG or a plain SVG,
which mesher checks when it installs the server), and optionally `name`,
`title` and `description`. Then add the
`mesher-remote-connector` topic. It shows on
Discover › **Remote MCP**. Anyone can also skip the catalog:
`mesher install https://mcp.agentrq.com/mcp`.

### A workflow

[`examples/workflow`](examples/workflow) is a workflow component: step
functions plus a `workflow` block in `manifest.json`. Its parts:

- **Settings:** `workflow.settings` is the JSON Schema of an object that
  mesher keeps per profile and gives every run as `run.settings`, with
  defaults applied, whatever started the run. Read it with
  `step.settings_as::<T>()` or `step.setting_at::<T>("/timeZone")`. Both fail
  with the JSON pointer of what is missing or doesn't fit. The schema holds no
  secrets: mesher refuses `writeOnly`, `format: "password"` and property
  names with `token`, `secret`, `password` or `apiKey` in them. Credentials
  belong to connectors.
- **Package:** [`workflow.json`](examples/workflow/workflow.json) sits next
  to the manifest and tells an import what to set up: the connectors to
  install (`time` is built in, so it lists none), the intakes and schedules
  that start the workflow, a `settingsExample`, and example inputs in
  [`examples/`](examples/workflow/examples). It needs a
  [`README.md`](examples/workflow/README.md) and an
  [`icon.svg`](examples/workflow/icon.svg). Its tests run
  `mesher_manifest::package::validate_package` (the `package` feature), the
  same rules mesher's import uses. They also run every example input and
  schedule input through the steps.
- **Catalog:** the workflows catalog lists a workflow only when its
  `manifest.json` has both an `icons` entry with a `data:` PNG or SVG and
  `instructions`: a short note for the model that calls it, saying how to
  start it and how to read its result (here: call `startRun` with
  `{"timeZone": "Asia/Tokyo"}`; `getRun` reads its progress and the
  finished run's `greeting`). mesher imports a workflow without them, but the catalog leaves
  it out. `scripts/ci.sh catalog` runs the catalog builders themselves on
  every manifest and workflow package here (it needs node 22 and a
  [mesher-connectors](https://github.com/meshersh/mesher-connectors)
  checkout, `MESHER_CONNECTORS_DIR` or `../mesher-connectors`); CI runs it
  on every push and pull request.

For published workflows that call AI connectors and AgentRQ, see
[meshersh/mesher-workflows](https://github.com/meshersh/mesher-workflows).

### Several connectors in one repository

Move each connector to a folder of its own,
`connectors/<group>/<category>/<name>/`, and put a `mesher-manifest.json`
like [`examples/multi/mesher-manifest.json`](examples/multi/mesher-manifest.json)
at the root. It links to one category index per category, such as
[`examples/multi/email.json`](examples/multi/email.json), which lists each
connector's `manifest.json` by its repository-relative path; the root
optionally adds `bundles` that install several connectors together. Release
each connector on its own under its `<name>-v<version>` tag, with one
`<name>.wasm`. For a real repository with several connectors, a bundle and
remote MCP servers, see
[meshersh/mesher-connectors](https://github.com/meshersh/mesher-connectors).

## With Claude Code

The [mesher plugin](https://github.com/meshersh/mesher/tree/main/plugins/claude)
has skills that build, check and publish connectors:

```sh
/plugin marketplace add meshersh/mesher
/plugin install agentrq-mesher@agentrq
```

## Licence

[Apache-2.0](LICENSE). The code you write from this template is yours to
license as you like.
