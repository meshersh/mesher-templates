#!/usr/bin/env node
// Checks the templates against the mesher-connectors catalog builders, which
// list a connector, a workflow or an intake only when it passes their rules:
//
//   node scripts/check-catalog.mjs [--connectors <mesher-connectors checkout>]
//
// (default: MESHER_CONNECTORS_DIR, else ../mesher-connectors; CI checks out
// its main branch.)
//
// - Every connector manifest (manifest.json at the root and under
//   examples/*/) goes through the builder's `parseManifest`
//   (scripts/catalog-rules.mjs). Beyond what mesher itself needs, the catalog
//   asks for `icons` with a data: PNG or SVG and for `instructions`, the note
//   for the model that uses the connector.
// - Every workflow package (examples/*/workflow.json) goes through the
//   workflows catalog builder's `readWorkflow`
//   (scripts/build-workflows-catalog.mjs), as if its directory were the root
//   of a workflows repository with a `<name>-v<manifest version>` release:
//   the package rules, its manifest (parseManifest again, then the workflow
//   rules), readme, icon, examples, and the connectors and intakes it names
//   against the builder's catalog.json and hooks-catalog.json.
// - Every intake that mesher-intakes.json lists goes through the intakes
//   catalog builder's `readHook` (scripts/build-hooks-catalog.mjs), with a
//   `<name>-v<version>` release: its intake.json and icon. A `setup` the
//   catalog would leave out is a problem too.
//
// Prints each problem and exits 1 if there is any.

import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

/** The name the builder is shown for the repository a template becomes. */
export const REPO = { fullName: 'meshersh/mesher-templates', defaultBranch: 'main' }

/** `name` under the root and under each directory of examples/, where there is one. */
export function filesNamed(root, name) {
  const examples = join(root, 'examples')
  const dirs = existsSync(examples)
    ? readdirSync(examples, { withFileTypes: true })
        .filter((entry) => entry.isDirectory())
        .map((entry) => join(examples, entry.name))
        .sort()
    : []
  return [root, ...dirs].map((dir) => join(dir, name)).filter((file) => existsSync(file))
}

/**
 * Fetchers for the builder that read the files under `dir` for any ref of
 * `REPO`, and answer the tag of `name` with a release at `version` that has
 * the `<name>.wasm` and `<name>.wasm.sha256` assets an import needs.
 */
export function localFetchers(dir, name, version) {
  const raw = `https://raw.githubusercontent.com/${REPO.fullName}/`
  const api = `https://api.github.com/repos/${REPO.fullName}/`
  const tag = `${name}-v${version}`
  const read = (url) => {
    if (!url.startsWith(raw)) return null
    const rest = url.slice(raw.length).split('/')
    const path = rest[0] === 'refs' ? rest.slice(3) : rest.slice(1)
    const file = join(dir, ...path.map(decodeURIComponent))
    return existsSync(file) ? readFileSync(file) : null
  }
  const fetchJson = async (url) => {
    if (url === `${api}git/matching-refs/tags/${name}-v`) return [{ ref: `refs/tags/${tag}` }]
    if (url !== `${api}releases/tags/${encodeURIComponent(tag)}`) return null
    const assets = [`${name}.wasm`, `${name}.wasm.sha256`].map((asset) => ({ name: asset, size: 1, digest: 'sha256:local' }))
    return { tag_name: tag, published_at: '', prerelease: false, assets }
  }
  return {
    fetchJson,
    fetchText: async (url) => read(url)?.toString('utf8') ?? null,
    fetchBytes: async (url) => read(url),
  }
}

/** Every problem the catalog builders of the checkout at `connectorsDir` find in the templates at `root`. */
export async function checkCatalog(root, { connectorsDir }) {
  const scripts = join(connectorsDir, 'scripts')
  if (!existsSync(join(scripts, 'build-workflows-catalog.mjs'))) {
    return [`no mesher-connectors checkout at ${connectorsDir}: set MESHER_CONNECTORS_DIR or --connectors`]
  }
  const load = (file) => import(pathToFileURL(join(scripts, file)).href)
  const { parseManifest } = await load('catalog-rules.mjs')
  const builder = await load('build-workflows-catalog.mjs')
  const { describeViolation } = await load('workflow-rules.mjs')
  const catalogs = {
    connectors: builder.connectorIndex(JSON.parse(readFileSync(join(connectorsDir, 'catalog.json'), 'utf8'))),
    hooks: builder.hookIndex(JSON.parse(readFileSync(join(connectorsDir, 'hooks-catalog.json'), 'utf8'))),
  }
  const problems = []
  for (const file of filesNamed(root, 'manifest.json')) {
    const path = relative(root, file)
    const parsed = parseManifest(readFileSync(file, 'utf8'), { path })
    if (!parsed.ok) problems.push(parsed.reason)
  }
  for (const file of filesNamed(root, 'workflow.json')) {
    const dir = dirname(file)
    const pkg = JSON.parse(readFileSync(file, 'utf8'))
    const manifest = JSON.parse(readFileSync(join(dir, pkg.manifest), 'utf8'))
    const read = await builder.readWorkflow(REPO, 'workflow.json', localFetchers(dir, pkg.name, manifest.version), catalogs)
    if (!read.ok) for (const found of read.violations) problems.push(`${relative(root, file)}: ${describeViolation(found)}`)
  }
  const index = join(root, 'mesher-intakes.json')
  if (existsSync(index)) {
    const { parseHookFile, parseHookIndex } = await load('hook-rules.mjs')
    const { readHook } = await load('build-hooks-catalog.mjs')
    const listed = parseHookIndex(readFileSync(index, 'utf8'), { file: 'mesher-intakes.json' })
    if (!listed.ok) problems.push(listed.reason)
    for (const path of listed.hooks ?? []) {
      const file = join(root, path)
      const parsed = parseHookFile(existsSync(file) ? readFileSync(file, 'utf8') : null, { path })
      const read = parsed.ok ? await readHook(REPO, path, localFetchers(root, parsed.hook.name, parsed.hook.version)) : parsed
      problems.push(...(read.ok ? read.warnings : [read.reason]))
    }
  }
  return problems
}

/** The command line: `--connectors <dir>`, else MESHER_CONNECTORS_DIR, else ../mesher-connectors. */
export async function main(argv, env, root, log = console.log) {
  const at = argv.indexOf('--connectors')
  const connectorsDir = resolve(root, at >= 0 ? argv[at + 1] : (env.MESHER_CONNECTORS_DIR ?? '../mesher-connectors'))
  const problems = await checkCatalog(root, { connectorsDir })
  for (const problem of problems) log(problem)
  log(problems.length === 0 ? 'check-catalog: every manifest and workflow package passes.' : `check-catalog: ${problems.length} problems.`)
  return problems.length === 0 ? 0 : 1
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exitCode = await main(process.argv.slice(2), process.env, resolve(dirname(fileURLToPath(import.meta.url)), '..'))
}
