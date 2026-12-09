import { beforeEach, describe, expect, it } from 'vitest';
import type { Duplicates } from '../ipc';
import { cachedDuplicates, clearDuplicatesCache, storeDuplicates } from './duplicatesCache';

const dup = (groups: number): Duplicates =>
  ({ groups: Array.from({ length: groups }, (_, i) => ({ key: `g${i}` })), files: groups, recoverable_bytes: 0, auto: { groups: 0, files: 0, bytes: 0 } }) as unknown as Duplicates;

describe('duplicatesCache', () => {
  beforeEach(() => clearDuplicatesCache());

  it('começa vazio e guarda o último resultado', () => {
    expect(cachedDuplicates()).toBeNull();
    expect(storeDuplicates(dup(2))).toBe(true);
    expect(cachedDuplicates()?.files).toBe(2);
  });

  it('avisa quando o resultado novo é igual ao anterior', () => {
    storeDuplicates(dup(2));
    expect(storeDuplicates(dup(2))).toBe(false);
    expect(storeDuplicates(dup(3))).toBe(true);
  });
});
