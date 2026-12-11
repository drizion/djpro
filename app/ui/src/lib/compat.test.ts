import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { COMPAT_DEVICES, testedCount } from './compat';

const doc = readFileSync(new URL('../../../../docs/MATRIZ_COMPATIBILIDADE.md', import.meta.url), 'utf8');

describe('matriz de compatibilidade', () => {
  it('a tela lista os mesmos modelos da matriz em docs/', () => {
    const rows = (doc.split('## 1. Aparelhos e firmware')[1] ?? '').split('\n## ')[0] ?? '';
    const models = [...rows.matchAll(/^\| ((?:CDJ|XDJ)-[\w-]+) \|/gm)].map((m) => m[1]);
    expect(COMPAT_DEVICES.map((d) => d.model)).toEqual(models);
  });

  it('só marca como testado com firmware e data registrados', () => {
    for (const d of COMPAT_DEVICES) {
      if (d.result !== 'untested') {
        expect(d.firmware, d.model).toBeTruthy();
        expect(d.date, d.model).toMatch(/^\d{4}-\d{2}-\d{2}$/);
      }
    }
  });

  it('conta os aparelhos testados', () => {
    expect(testedCount(COMPAT_DEVICES)).toBe(COMPAT_DEVICES.filter((d) => d.result !== 'untested').length);
  });
});
