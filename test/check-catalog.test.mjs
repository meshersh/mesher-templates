// Tests of scripts/check-catalog.mjs: node --test test/*.test.mjs, with a
// mesher-connectors checkout at MESHER_CONNECTORS_DIR (or ../mesher-connectors).

import assert from 'node:assert/strict'
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath } from 'node:url'

import { REPO, checkCatalog, filesNamed, localFetchers, main } from '../scripts/check-catalog.mjs'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const connectorsDir = resolve(root, process.env.MESHER_CONNECTORS_DIR ?? '../mesher-connectors')
const scratch = mkdtempSync(join(tmpdir(), 'check-catalog-'))
after(() => rmSync(scratch, { recursive: true, force: true }))

/** A copy of the templates' workflow example as examples/workflow of a new root, `change` applied to its manifest. */
function workflowRoot(name, change = (manifest) => manifest) {
  const dir = join(scratch, name)
  const example = join(dir, 'examples', 'workflow')
  mkdirSync(example, { recursive: true })
  for (const file of ['workflow.json', 'README.md', 'icon.svg', 'examples']) {
    cpSync(join(root, 'examples', 'workflow', file), join(example, file), { recursive: true })
  }
  const manifest = JSON.parse(readFileSync(join(root, 'examples', 'workflow', 'manifest.json'), 'utf8'))
  writeFileSync(join(example, 'manifest.json'), JSON.stringify(change(manifest)))
  return dir
}

test('every template passes the catalog builders', async () => {
  assert.deepEqual(await checkCatalog(root, { connectorsDir }), [])
})

test('a manifest with no instructions is left out', async () => {
  const dir = workflowRoot('no-instructions', ({ instructions, ...rest }) => rest)
  const problems = await checkCatalog(dir, { connectorsDir })
  assert.equal(problems.length, 2)
  assert.match(problems[0], /^examples\/workflow\/manifest\.json: "instructions" is required/)
  assert.match(problems[1], /^examples\/workflow\/workflow\.json: .*"instructions" is required.*\[package-manifest\]$/)
})

test('a manifest with no data: icon is left out', async () => {
  const dir = workflowRoot('https-icon', (manifest) => ({ ...manifest, icons: [{ src: 'https://example.com/icon.svg', mimeType: 'image/svg+xml' }] }))
  const problems = await checkCatalog(dir, { connectorsDir })
  assert.equal(problems.length, 2)
  assert.match(problems[0], /"icons" needs a data: icon/)
})

test('a root manifest is checked too', async () => {
  const dir = join(scratch, 'root-manifest')
  mkdirSync(dir)
  writeFileSync(join(dir, 'manifest.json'), '{}')
  const problems = await checkCatalog(dir, { connectorsDir })
  assert.equal(problems.length, 1)
  assert.match(problems[0], /^manifest\.json: "manifestVersion" must be 1/)
})

/** A new root whose index lists one intake, `change` applied to its intake.json. */
function intakeRoot(name, change) {
  const dir = join(scratch, name)
  mkdirSync(join(dir, 'intake'), { recursive: true })
  writeFileSync(join(dir, 'mesher-intakes.json'), '{"manifestVersion":1,"intakes":[{"manifest":"intake/intake.json"}]}')
  cpSync(join(root, 'examples', 'workflow', 'icon.svg'), join(dir, 'intake', 'icon.svg'))
  const intake = {
    abiVersion: 1,
    name: 'deploys',
    version: '1.2.0',
    group: 'software',
    category: 'developer-tools',
    icon: 'icon.svg',
    inputs: [{ name: 'secret', type: 'string', secret: true, required: true }],
    events: [{ name: 'deploy' }],
  }
  writeFileSync(join(dir, 'intake', 'intake.json'), JSON.stringify(change(intake)))
  return dir
}

test('an intake the catalog would leave out, or list without its setup, is a problem', async () => {
  const check = (name, change) => checkCatalog(intakeRoot(name, change), { connectorsDir })
  assert.deepEqual(await check('intake', (intake) => intake), [])
  assert.match((await check('intake-group', ({ group, ...rest }) => rest)).join(), /^intake\/intake\.json: .*group/)
  assert.match((await check('intake-icon', (intake) => ({ ...intake, icon: 'none.svg' }))).join(), /its icon intake\/none\.svg is not in deploys-v1\.2\.0/)
  assert.match((await check('intake-setup', (intake) => ({ ...intake, setup: {} }))).join(), /setup: .*listed without it/)
})

test('an intakes index that lists nothing, or a file that is not there, is a problem', async () => {
  const dir = intakeRoot('intake-index', (intake) => intake)
  rmSync(join(dir, 'intake', 'intake.json'))
  assert.deepEqual(await checkCatalog(dir, { connectorsDir }), ['No intake/intake.json in this repository.'])
  writeFileSync(join(dir, 'mesher-intakes.json'), '{"manifestVersion":1,"intakes":[]}')
  assert.match((await checkCatalog(dir, { connectorsDir })).join(), /^mesher-intakes\.json: "intakes" lists each intake/)
})

test('filesNamed finds the root and examples/*, in order, and nothing else', () => {
  const dir = join(scratch, 'files')
  mkdirSync(join(dir, 'examples', 'b'), { recursive: true })
  mkdirSync(join(dir, 'examples', 'a'), { recursive: true })
  mkdirSync(join(dir, 'examples', 'none'), { recursive: true })
  for (const at of ['', 'examples/a', 'examples/b']) writeFileSync(join(dir, at, 'manifest.json'), '{}')
  writeFileSync(join(dir, 'examples', 'manifest.json'), '{}')
  assert.deepEqual(filesNamed(dir, 'manifest.json'), ['manifest.json', 'examples/a/manifest.json', 'examples/b/manifest.json'].map((file) => join(dir, file)))
  assert.deepEqual(filesNamed(join(dir, 'examples', 'none'), 'manifest.json'), [])
})

test('localFetchers serves the files and one release, and nothing else', async () => {
  const dir = join(root, 'examples', 'workflow')
  const { fetchJson, fetchText, fetchBytes } = localFetchers(dir, 'example-workflow', '0.1.0')
  const raw = `https://raw.githubusercontent.com/${REPO.fullName}`
  const api = `https://api.github.com/repos/${REPO.fullName}`
  assert.equal(await fetchText(`${raw}/main/workflow.json`), readFileSync(join(dir, 'workflow.json'), 'utf8'))
  assert.deepEqual(await fetchBytes(`${raw}/refs/tags/example-workflow-v0.1.0/examples/tokyo.json`), readFileSync(join(dir, 'examples', 'tokyo.json')))
  assert.equal(await fetchText(`${raw}/main/missing.json`), null)
  assert.equal(await fetchBytes('https://example.com/workflow.json'), null)
  assert.deepEqual(await fetchJson(`${api}/git/matching-refs/tags/example-workflow-v`), [{ ref: 'refs/tags/example-workflow-v0.1.0' }])
  const release = await fetchJson(`${api}/releases/tags/example-workflow-v0.1.0`)
  assert.deepEqual(release.assets.map((asset) => asset.name), ['example-workflow.wasm', 'example-workflow.wasm.sha256'])
  assert.equal(await fetchJson(`${api}/releases/tags/other-v1.0.0`), null)
})

test('main reports and exits by what it finds', async () => {
  const lines = []
  assert.equal(await main(['--connectors', connectorsDir], {}, root, (line) => lines.push(line)), 0)
  assert.deepEqual(lines, ['check-catalog: every manifest and workflow package passes.'])

  lines.length = 0
  const missing = join(scratch, 'no-checkout')
  assert.equal(await main([], { MESHER_CONNECTORS_DIR: missing }, root, (line) => lines.push(line)), 1)
  assert.deepEqual(lines, [`no mesher-connectors checkout at ${missing}: set MESHER_CONNECTORS_DIR or --connectors`, 'check-catalog: 1 problems.'])
})
