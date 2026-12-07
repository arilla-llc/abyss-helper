// Запуск e2e/compress-png.py любым найденным Python (python3 / python / py); без Python — пропуск.
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const script = path.join(path.dirname(fileURLToPath(import.meta.url)), 'compress-png.py');
const args = [script, ...process.argv.slice(2)];
for (const py of ['python3', 'python', 'py']) {
  const r = spawnSync(py, args, { stdio: 'inherit' });
  if (!r.error) process.exit(r.status ?? 0);
}
console.warn('Python не найден — PNG не сжаты (нужен Python 3 с Pillow, или pngquant/oxipng в PATH).');
