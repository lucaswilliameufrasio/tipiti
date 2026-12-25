// Prints a recording directory's transcript using the app's own domain code.
//   bun scripts/export-recording.ts <recording-dir> [txt|md|srt]
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { toMarkdown, toSrt, toTxt } from '../src/domain/export'
import { buildTranscript, parseBlock, type BlockFile } from '../src/domain/transcript'

const [dir, format = 'md'] = process.argv.slice(2)
if (dir === undefined) {
  console.error('uso: bun scripts/export-recording.ts <dir> [txt|md|srt]')
  process.exit(2)
}
const tdir = join(dir, 'transcript')
const blocks = readdirSync(tdir)
  .filter((n) => /^block-\d{4}\.json$/.test(n))
  .map((n) => parseBlock(readFileSync(join(tdir, n), 'utf8')))
  .filter((b): b is BlockFile => b !== undefined)
const { passages } = buildTranscript(blocks)
const title = dir.split('/').filter(Boolean).pop() ?? 'transcricao'
process.stdout.write(format === 'txt' ? toTxt(title, passages) : format === 'srt' ? toSrt(passages) : toMarkdown(title, passages, `${passages.length} trechos`))
