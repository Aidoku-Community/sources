pub const SETUP: &str = r#"(() => {
	const blobs = (window.__aidokuBlobs = new Map());
	const origCreate = URL.createObjectURL.bind(URL);
	URL.createObjectURL = obj => {
		const blobUrl = origCreate(obj);
		if (obj instanceof Blob) blobs.set(blobUrl, obj);
		return blobUrl;
	};
	if (location.hostname.endsWith('madaradex.org')) {
		try {
			document.cookie = 'mdxr_age_v1=1; Path=/; Max-Age=31536000; SameSite=Lax; Secure';
		} catch (_) {}
		const origRect = Element.prototype.getBoundingClientRect;
		Element.prototype.getBoundingClientRect = function() {
			const r = origRect.call(this);
			if ((r.width === 0 || r.height === 0) && this.hasAttribute?.('data-mdx-reader-page')) {
				return new DOMRect(0, 0, 390, 600);
			}
			return r;
		};
	}
	window.__aidokuPages = () => {
		if (document.documentElement.classList.contains('mdxr-age-required')) {
			document.querySelector('[data-mdxr-age-accept]')?.click();
			document.documentElement.classList.remove('mdxr-age-required');
			document.documentElement.classList.add('mdxr-age-accepted');
			document.dispatchEvent(new Event('mdxr:age-accepted'));
		}
		const pages = document.querySelectorAll('.mdxr-reader-page');
		if (pages.length) return pages;
		const wrappers = document.querySelectorAll('.reading-content .page-break');
		return wrappers.length ? wrappers : document.querySelectorAll('img.wp-manga-chapter-img');
	};
})()"#;

pub const RENDER_PAGE: &str = r#"async index => {
	const page = window.__aidokuPages()[index];
	if (!page) return '';
	const target = page.matches('img[data-mdx-reader-page]') ? page : page.querySelector('img[data-mdx-reader-page]');
	if (target) target.dispatchEvent(new Event('mdxr:page-focus', { bubbles: true }));
	for (let i = 0; i < 300; i++) {
		const retry = document.querySelector('.mdx-image-verification--active .mdx-image-verification__card > button');
		if (retry && !retry.hidden) {
			const msg = document.querySelector('#mdx-verification-message')?.textContent?.trim();
			throw new Error(msg || 'Chapter verification failed on MadaraDex');
		}
		const image = page.matches('img') ? page : page.querySelector('img.wp-manga-chapter-img');
		const src = image?.currentSrc || image?.getAttribute('src') || '';
		if (/^(https:|data:image\/)/.test(src) && image.naturalWidth > 1 && image.naturalHeight > 1) return src;
		if (src.startsWith('blob:')) {
			const blob = window.__aidokuBlobs?.get(src) || await (await fetch(src)).blob();
			window.__aidokuBlobs?.delete(src);
			return await new Promise((resolve, reject) => {
				const reader = new FileReader();
				reader.onload = () => resolve(String(reader.result || ''));
				reader.onerror = () => reject(new Error('Failed to read page image'));
				reader.readAsDataURL(blob);
			});
		}
		const canvas = page.matches('canvas') ? page : page.querySelector('canvas');
		if (canvas?.width > 1 && canvas.height > 1 && !(canvas.width === 300 && canvas.height === 150)) {
			return canvas.toDataURL('image/jpeg', 0.9);
		}
		await new Promise(resolve => setTimeout(resolve, 60));
	}
	const msg = document.querySelector('#mdx-verification-message')?.textContent?.trim() || '';
	throw new Error(msg ? `Verification did not complete: ${msg}` : `Page ${index + 1} did not load`);
}"#;
