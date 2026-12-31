/** A picture chosen from the computer, as an address that can stand in the text. */
export const readPhoto = (x: Blob) =>
  new Promise<string>((ok, no) => {
    const r = new FileReader();
    r.onload = () => ok(r.result as string);
    r.onerror = () => no(r.error);
    r.readAsDataURL(x);
  });

/** No wider than `most` pixels (0: as it is). GIFs stay as they are, or they would stop moving. */
export async function lighten(src: string, most: number): Promise<string> {
  const image = new Image();
  image.src = src;
  await image.decode();
  if (!most || image.naturalWidth <= most || src.startsWith('data:image/gif')) return src;
  const canvas = document.createElement('canvas');
  canvas.width = most;
  canvas.height = Math.max(1, Math.round((image.naturalHeight * most) / image.naturalWidth));
  const pen = canvas.getContext('2d')!;
  pen.imageSmoothingQuality = 'high';
  pen.drawImage(image, 0, 0, canvas.width, canvas.height);
  // Only a photo can lose what is behind it: a logo keeps its transparent background.
  const small = src.startsWith('data:image/jpeg')
    ? canvas.toDataURL('image/jpeg', 0.88)
    : canvas.toDataURL('image/png');
  return small.length < src.length ? small : src;
}
