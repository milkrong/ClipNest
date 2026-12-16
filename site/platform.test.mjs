import test from 'node:test';
import assert from 'node:assert/strict';
import { platform } from './platform.mjs';

const arm = { architecture: 'arm', bitness: '64' };
const x64 = { architecture: 'x86', bitness: '64' };

test('prefer only supported desktop architectures', () => {
  assert.equal(platform({ platform: 'MacIntel' }, arm), 'mac');
  assert.equal(platform({ platform: 'Win32' }, x64), 'windows');
  assert.equal(platform({ platform: 'Linux x86_64' }, arm), 'linux');
  assert.equal(platform({ platform: 'Linux aarch64' }), 'linux');
  assert.equal(platform({ platform: 'Win32', userAgent: 'Windows NT 10.0; Win64; x64' }), 'windows');
});

test('leave all packages available without a recommendation for other devices', () => {
  assert.equal(platform({ platform: 'MacIntel' }, x64), undefined);
  assert.equal(platform({ platform: 'MacIntel' }), undefined);
  assert.equal(platform({ platform: 'Linux x86_64' }, x64), undefined);
  assert.equal(platform({ platform: 'Win32' }, arm), undefined);
  assert.equal(platform({ platform: 'Win32' }, { architecture: 'x86', bitness: '32' }), undefined);
  assert.equal(platform({ platform: 'MacIntel', maxTouchPoints: 5 }, arm), undefined);
  assert.equal(platform({ platform: 'Linux aarch64', userAgent: 'Android' }, arm), undefined);
  assert.equal(platform({ userAgentData: { mobile: true, platform: 'Linux' } }, arm), undefined);
});
