"""Run the Playwright CLI smoke script without Windows shell argument rewriting."""
from pathlib import Path
import os
import shutil
import subprocess
import sys

shim = shutil.which('playwright-cli')
if not shim:
    raise SystemExit('playwright-cli is required; start Vite on port 1426 first')
cli = Path(shim).parent / 'node_modules/@playwright/cli/playwright-cli.js'
code = Path(__file__).with_name('posttool-ui-smoke.js').read_text(encoding='utf-8').strip().removesuffix(';')
session = sys.argv[1] if len(sys.argv) > 1 else 'posttool'
args = [f'-s={session}', 'run-code']
if os.name == 'nt' and cli.exists():
    # The complete scenario can exceed the Windows CreateProcess argument limit.
    launcher = "process.argv.push(require('node:fs').readFileSync(0, 'utf8')); require(process.argv[1]);"
    command = ['node', '-e', launcher, str(cli), *args]
else:
    command = [shim, *args, code]
result = subprocess.run(command, input=code if os.name == 'nt' and cli.exists() else None,
                        encoding='utf-8', errors='replace', stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
sys.stdout.buffer.write(result.stdout.encode('utf-8'))
sys.exit(result.returncode or (1 if '### Error' in result.stdout else 0))
