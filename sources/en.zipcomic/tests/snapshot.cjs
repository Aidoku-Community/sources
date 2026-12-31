const { JSDOM } = require('jsdom');
const { readFileSync } = require('node:fs');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const script = readFileSync(require('node:path').join(__dirname, '../src/snapshot.js'), 'utf8');
let checks = 0;
function snapshot(html, path = '/') {
    const dom = new JSDOM(html, {url: `https://www.zipcomic.com${path}`});
    Object.defineProperty(dom.window.document, 'readyState', {value: 'complete'});
    return JSON.parse(vm.runInNewContext(script, {
        document: dom.window.document, location: dom.window.location, URL
    }));
}
function test(name, fn) { fn(); checks++; console.log(`PASS ${name}`); }
const wrap = html => `<title>ZipComic</title><main id="main-container">${html}</main>`;
test('loaded real ZipComic ID layout becomes ready', () => {
    const data = snapshot('<title>Hot Comic - Read and download comic</title><main id="main-container"><a href="/example"><img class="img-responsive" src="/img/cover.jpg" alt="Example"></a></main>');
    assert.equal(data.state, 'ready');
    assert.equal(data.cards.length, 1);
});
test('Aidoku login cookie filter includes Cloudflare parent-domain cookies', () => {
    const settings = JSON.parse(readFileSync(require('node:path').join(__dirname, '../res/settings.json'), 'utf8'));
    const login = settings.flatMap(group => group.items).find(item => item.key === 'verify');
    const host = new URL(login.url).hostname;
    // Aidoku WKWebView.getCookies(for:) uses cookie.domain.contains(domain).
    assert.equal('.zipcomic.com'.includes(host), true);
    assert.equal('www.zipcomic.com'.includes(host), true);
});
test('challenge and loading states cannot become empty successful lists', () => {
    assert.equal(snapshot('<title>Just a moment...</title>').state, 'verification');
    assert.equal(snapshot('<title>Blank</title>').state, 'loading');
    assert.equal(snapshot(wrap('<div id="challenge-stage"></div>')).state, 'verification');
});
test('missing content is recognized even without the site layout', () => {
    assert.equal(snapshot('<title>404 Not Found</title>').state, 'missing');
});
test('cards normalize URLs, deduplicate series and exclude issue/external links', () => {
    const card = (href, src='/img/series/cover.jpg') => `<a href="${href}"><img class="img-responsive" src="${src}" alt="Example Comic"></a>`;
    const data = snapshot(wrap(card('/example') + card('/example') + card('/example-issue-1') +
        card('https://other.test/foreign') + card('/genre/action') + card('/invalid', '/advert.jpg')));
    assert.deepEqual(data.cards, [{key:'example', title:'Example Comic', cover:'https://www.zipcomic.com/img/series/cover.jpg'}]);
});
test('pagination checks the next page rather than presence of any link', () => {
    const links = '<div class="pagination"><a href="?kwd=test&amp;p=1">1</a><a href="?kwd=test&amp;p=3">3</a></div>';
    assert.equal(snapshot(wrap(links), '/search?kwd=test&p=2').next, true);
    assert.equal(snapshot(wrap(links), '/search?kwd=test&p=3').next, false);
    assert.equal(snapshot(wrap(''), '/search?kwd=missing&p=1').cards.length, 0);
});
test('metadata preserves separate creators, site Artis label and genres', () => {
    const data = snapshot(wrap('<h1>Example &amp; Friends</h1><img src="/img/cover.jpg">' +
        '<div><strong class="text-success">Author:</strong> <a>One</a>, <a>Two</a></div>' +
        '<div><strong class="text-success">Artis:</strong> <a>Artist</a></div>' +
        '<div><strong class="text-success">Status:</strong> <span>OnGoing</span></div>' +
        '<div><strong class="text-success">Genre:</strong> <a>Mature</a></div>'));
    assert.equal(data.hasDetails, true);
    assert.equal(data.title, 'Example & Friends');
    assert.deepEqual(data.info.author.links, ['One', 'Two']);
    assert.deepEqual(data.info.artis.links, ['Artist']);
    assert.equal(data.info.status.text, 'OnGoing');
    assert.deepEqual(data.info.genre.links, ['Mature']);
});
test('issue table excludes malformed sidebar links, duplicates and download anchors', () => {
    const row = (slug, name) => `<tr><td>1</td><td><a href="/${slug}">${name}</a></td><td><a href="https://download.test/a">Download</a></td></tr>`;
    const data = snapshot(wrap('<a href="/badbad-issue-1">Sidebar</a><table>' +
        row('example-issue-1', 'Issue #1') + row('example-issue-1', 'Duplicate') +
        row('example-issue-1-5', 'Issue #1.5') + row('example-issue-annual-1', 'Issue # Annual 1') +
        row('example-issue-full', 'Issue # Full') + '</table>'));
    assert.equal(data.hasChapters, true);
    assert.deepEqual(data.chapters.map(x=>x.number), [1, 1.5, null, null]);
    assert.equal(data.chapters.length, 4);
});
test('reader preserves image order and signed queries, resolves relative URLs', () => {
    const data = snapshot(wrap('<div id="images"><img src="//cdn.test/1.jpg?s=a-b_1&amp;x=2"><img src="/img/2.jpg"></div>'));
    assert.equal(data.hasReader, true);
    assert.deepEqual(data.images, ['https://cdn.test/1.jpg?s=a-b_1&x=2', 'https://www.zipcomic.com/img/2.jpg']);
});
test('reader rejects missing images, placeholders and non-HTTP URLs as a whole', () => {
    for (const value of ['', 'data:image/png;base64,x', 'javascript:alert(1)', '/grey.png', '/placeholder.jpg']) {
        const data = snapshot(wrap(`<div id="images"><img src="/img/1.jpg"><img src="${value}"></div>`));
        assert.deepEqual(data.images, []);
    }
    assert.deepEqual(snapshot(wrap('<div id="images"></div>')).images, []);
});
test('live genre sidebar preserves all labels/order and strips count badges', () => {
    const fixture = readFileSync(require('node:path').join(__dirname, 'fixtures/genre-adventure.html'), 'utf8');
    const data = snapshot(fixture, '/genre/adventure');
    assert.equal(data.genres.length, 50);
    assert.deepEqual(data.genres.slice(0, 3).map(g=>g.title), ['Adventure', 'Action', 'Superhero']);
    assert.deepEqual(data.genres.find(g=>g.key==='movies-tv'), {key:'movies-tv', title:'Movies & TV'});
    assert.equal(data.genres.at(-1).title, 'Teen');
    assert.equal(data.next, true);
    const setting = JSON.parse(readFileSync(require('node:path').join(__dirname, '../res/settings.json'), 'utf8'))
        .flatMap(g=>g.items).find(s=>s.key==='homeGenres');
    assert.deepEqual(setting.values, data.genres.map(g=>g.key));
    assert.deepEqual(setting.titles, data.genres.map(g=>g.title));
    assert.deepEqual(setting.default, data.genres.slice(0,8).map(g=>g.key));
});
test('genre discovery excludes inline tags/external links and deduplicates sidebar', () => {
    const anchor = (href, label) => `<a href="${href}">${label}</a>`;
    const data = snapshot(wrap(anchor('/genre/action','Inline tag') + '<ul class="nav-stacked">' +
        anchor('/genre/action','Action <span class="badge">16,000</span>') +
        anchor('/genre/action','Duplicate') + anchor('https://evil.test/genre/horror','Foreign') +
        anchor('/genre/../search','Invalid') + anchor('javascript:alert(1)','Invalid') + '</ul>'));
    assert.deepEqual(data.genres, [{key:'action',title:'Action'}]);
});
test('small final genre page has its two comics and no next page', () => {
    const fixture = readFileSync(require('node:path').join(__dirname, 'fixtures/genre-teen.html'), 'utf8');
    const data = snapshot(fixture, '/genre/teen');
    assert.equal(data.cards.length, 2);
    assert.equal(data.next, false);
});
test('observed Hickman layout extracts artists and synopsis without recent issues', () => {
    const fixture = readFileSync(require('node:path').join(__dirname, 'fixtures/series-hickman.html'), 'utf8');
    const data = snapshot(fixture, '/fantastic-four-by-jonathan-hickman-the-complete-collection');
    assert.deepEqual(data.info.artis.links, ['Neil Edwards', 'Sean Chen', 'Dale Eaglesham', 'Adi Granov']);
    assert.equal(data.description, 'A fixture synopsis. Second paragraph continues here.');
    assert.equal(data.description.includes('Last updated'), false);
});
test('missing synopsis stays absent rather than borrowing status or issue titles', () => {
    const data = snapshot(wrap('<h1>Example</h1>' +
        '<div class="push-10-t"><strong class="text-success">Status:</strong> Completed</div>' +
        '<div class="row push-10-t"><strong class="text-success">Artis:</strong> Artist</div>' +
        '<div class="push-10-t"></div><h5 class="push-10-t">Last updated</h5><ul><li>Issue 1</li></ul>'));
    assert.equal(data.description, null);
});
console.log(`${checks} snapshot checks passed`);
