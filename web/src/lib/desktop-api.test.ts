import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  AuthError,
  getAuthToken,
  getPolicy,
  isDesktopApp,
  setAuthToken
} from './desktop-api';

describe('desktop-api bridge', () => {
  const storage = new Map<string, string>();

  beforeEach(() => {
    storage.clear();
    vi.stubGlobal('localStorage', {
      getItem: (k: string) => storage.get(k) ?? null,
      setItem: (k: string, v: string) => { storage.set(k, v); },
      removeItem: (k: string) => { storage.delete(k); }
    });
    vi.stubGlobal('window', {});
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('stores, trims, and clears auth tokens', () => {
    expect(getAuthToken()).toBe('');
    setAuthToken('  secret-token  ');
    expect(getAuthToken()).toBe('secret-token');
    setAuthToken('   ');
    expect(getAuthToken()).toBe('');
  });

  it('routes to Tauri IPC when __TAURI_INTERNALS__ is present', async () => {
    const invoke = vi.fn().mockResolvedValue({ base_currency: 'INR', buckets: [] });
    vi.stubGlobal('window', { __TAURI_INTERNALS__: { invoke } });
    expect(isDesktopApp()).toBe(true);
    const policy = await getPolicy();
    expect(invoke).toHaveBeenCalledWith('get_policy');
    expect(policy.base_currency).toBe('INR');
  });

  it('injects Bearer header and maps 401 to AuthError in HTTP mode', async () => {
    expect(isDesktopApp()).toBe(false);
    setAuthToken('tok123');
    const fetchMock = vi.fn().mockResolvedValueOnce({
      ok: false,
      status: 401,
      text: async () => 'Unauthorized'
    });
    vi.stubGlobal('fetch', fetchMock);

    await expect(getPolicy()).rejects.toBeInstanceOf(AuthError);
    expect(fetchMock).toHaveBeenCalledWith('/api/v1/policy', {
      headers: {
        'Content-Type': 'application/json',
        Authorization: 'Bearer tok123'
      }
    });
  });
});
