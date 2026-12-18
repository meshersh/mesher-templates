# Workflow starter

A starting point for a workflow. It asks the built-in `time` connector what
time it is, then greets with the answer. The greeting word and the default
time zone come from its settings. If the call fails, it falls back to a
plain greeting.

```mermaid
graph LR
  fetch -- ok --> greet
  fetch -- err --> fallback
```

## Triggers

- **Manual:** `startRun` with an input such as `{"timeZone": "Asia/Tokyo"}`
  ([`examples/tokyo.json`](examples/tokyo.json)). Without a `timeZone`, the
  settings' one is used.
- **Schedule (optional):** every weekday at 9:00, Europe/Berlin. The import
  lets you change the time zone or turn it off.

## Connectors

None to install: `time` is built into every mesher.

## Settings

| Pointer | Type | Default | What it does |
|---------|------|---------|--------------|
| `/timeZone` | string | `UTC` | The IANA time zone to ask for when a run's input names none |
| `/greeting/word` | string, 1 to 64 characters | `Hello` | The word to greet with |

Example:

```json
{ "timeZone": "Europe/Istanbul", "greeting": { "word": "Merhaba" } }
```

Settings hold no secrets: credentials belong to connectors.

## Import

- **Web UI:** Discover › Workflows › Workflow starter › Import.
- **CLI:** `mesher workflows import <owner>/<repo>/example-workflow --profile default --settings @settings.json`.

## Try it

Run it with the package's example: `startRun {"input": {"timeZone": "Asia/Tokyo"}}`.
The run ends with `{"greeting": "Hello! It is …"}`.

## Limits and failure modes

- If `time.now` fails twice (one retry), the run ends with a plain greeting,
  and the error goes into `note`.
- If the settings don't fit their schema (for example, `greeting.word` isn't
  a string), the `greet` step fails and names the setting at fault.
