import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const script = readFileSync(new URL('./language.js', import.meta.url), 'utf8');

function visit(url, language, saved, blocked = false) {
  let redirect;
  const location = new URL(url, 'https://clipnest.cattenbox.com');
  location.replace = target => { redirect = target; };
  const localStorage = {
    getItem() { return saved; },
    setItem(key, value) { saved = value; },
  };
  runInNewContext(script, { location, navigator: { language }, URLSearchParams,
    localStorage: blocked ? undefined : localStorage });
  return [redirect, saved];
}

test('root follows the browser language and preserves the installation anchor', () => {
  assert.deepEqual(visit('/#install', 'zh-CN'), ['/zh/#install', undefined]);
  assert.deepEqual(visit('/', 'fr'), [undefined, undefined]);
  assert.deepEqual(visit('/', 'zh', undefined, true), ['/zh/', undefined]);
});

test('an explicit locale takes priority and the next visit remembers it', () => {
  assert.deepEqual(visit('/en/', 'zh', 'zh'), [undefined, 'en']);
  assert.deepEqual(visit('/zh/', 'en', 'en'), [undefined, 'zh']);
  assert.deepEqual(visit('/', 'zh', 'en'), [undefined, 'en']);
  assert.deepEqual(visit('/', 'en', 'zh'), ['/zh/', 'zh']);
  assert.deepEqual(visit('/?lang=zh-CN', 'en', 'en'), ['/zh/', 'zh']);
  assert.deepEqual(visit('/?lang=en', 'zh', 'zh'), [undefined, 'en']);
  assert.deepEqual(visit('/en/', 'zh', undefined, true), [undefined, undefined]);
});
