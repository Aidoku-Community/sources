const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');
const script = fs.readFileSync(path.join(__dirname, '../src/reader.js'), 'utf8');

function snapshot(data, state, options = {}) {
    const root = options.production
        ? {_vnode: {component: {proxy: state}}}
        : {__vue_app__: {_instance: {proxy: state}}};
    const context = {window: {__DATA__: data}, document: {querySelector: () => root}};
    const text = vm.runInNewContext(script, context);
    return text ? JSON.parse(text) : null;
}

(async () => {
    const images = ['/1.jpg', '/2.jpg', '/extra.jpg'];
    assert.deepEqual(await snapshot({images, pages: 2}, {hydrating: false}), {images: images.slice(0, 2), pages: 2});
    assert.deepEqual(await snapshot({images, pages: 2}, {hydrating: false}, {production: true}), {images: images.slice(0, 2), pages: 2});
    const state = {hydrating: true};
    assert.equal(snapshot({images, pages: 2}, state), null);
    state.hydrating = false;
    assert.deepEqual(snapshot({images, pages: 2}, state), {images: images.slice(0, 2), pages: 2});
    for (const [data, state] of [
        [{images, pages: 2}, {hydrating: true}],
        [{images, pages: 2}, {hydrating: false, hydrErr: true}],
        [{images: ['/grey.png'], pages: 1}, {hydrating: false}],
        [{images: ['/1.jpg'], pages: 2}, {hydrating: false}],
        [undefined, undefined]
    ]) {
        assert.equal(snapshot(data, state), null);
    }
    console.log('Reader snapshot: 9 cases passed');
})().catch(error => {console.error(error); process.exit(1);});
