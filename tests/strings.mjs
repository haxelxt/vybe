import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';

test('stesse chiavi Android in italiano e inglese',()=>{
 const keys=suffix=>Array.from(readFileSync(`android/src/main/res/values${suffix}/strings.xml`,'utf8')
  .matchAll(/<string name="([^"]+)"/g),m=>m[1]).sort();
 assert.ok(keys('').length>0);
 assert.deepEqual(keys(''),keys('-it'));
});

test('stesse chiavi web in italiano e inglese',()=>{
 const source=readFileSync('web/app.js','utf8').match(/const messages=(\{[\s\S]*?\n\});/)[1];
 const {en,it}=runInNewContext('('+source+')');
 assert.deepEqual(Object.keys(it).sort(),Object.keys(en).sort());
 assert.equal(it.avatars.length,4);
 assert.equal(en.avatars.length,4);
});
