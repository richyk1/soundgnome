/** Lists and small tiles, or anything shown bigger than about 100px. */
export type ArtSize = 'small' | 'large';

const PX: Record<ArtSize, number> = { small: 200, large: 500 };

/**
 * The address of a cover at the size it is shown. Sites hand out small previews
 * (SoundCloud 100px, YouTube Music 60px, Spotify 300px), but serve bigger ones
 * under the same name. An address in any other form is left as it is.
 */
export function artwork(src: string, size: ArtSize): string {
  const px = PX[size];
  if (/^\/api\/tracks\/\d+\/cover$/.test(src)) return size === 'large' ? `${src}?size=large` : src;
  if (/^https:\/\/i1\.sndcdn\.com\//.test(src)) return src.replace(/-(?:large|t\d+x\d+)(?=\.\w+$)/, `-t${px}x${px}`);
  if (/^https:\/\/[^/]+\.(?:googleusercontent|ggpht)\.com\//.test(src)) {
    return src
      .replace(/=s\d+/, `=s${px}`)
      .replace(/=w(\d+)-h(\d+)/, (same, w: string, h: string) => {
        const scale = px / Math.min(+w, +h);
        return scale > 1 ? `=w${Math.round(+w * scale)}-h${Math.round(+h * scale)}` : same;
      });
  }
  if (size === 'large') {
    // 300px and 640px covers differ in this part of the name.
    if (/(?:scdn\.co|spotifycdn\.com)\/image\//.test(src)) return src.replace('ab67616d00001e02', 'ab67616d0000b273');
    if (/\/\/i\.ytimg\.com\/vi\//.test(src)) return src.replace(/\/[^/]+$/, '/maxresdefault.jpg');
  }
  return src;
}

/** YouTube answers a missing size with a tiny grey picture instead of an error. */
export const isPlaceholder = (img: HTMLImageElement) => img.naturalWidth <= 120 && img.src.includes('ytimg.com');
