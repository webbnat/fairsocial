export type CloakPreview = {
  originalUrl: string;
  cloakedUrl: string;
  psnr: number;
};

function psnr(a: Uint8ClampedArray, b: Uint8ClampedArray): number {
  let mse = 0;
  for (let i = 0; i < a.length; i += 4) {
    for (let c = 0; c < 3; c++) {
      const d = a[i + c] - b[i + c];
      mse += d * d;
    }
  }
  mse /= (a.length / 4) * 3;
  if (mse === 0) return 99;
  return 10 * Math.log10((255 * 255) / mse);
}

export async function cloakFile(file: File): Promise<CloakPreview> {
  const bitmap = await createImageBitmap(file);
  const canvas = document.createElement("canvas");
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("canvas");
  ctx.drawImage(bitmap, 0, 0);
  const original = ctx.getImageData(0, 0, canvas.width, canvas.height);
  const cloaked = ctx.createImageData(canvas.width, canvas.height);
  const src = original.data;
  const dst = cloaked.data;
  const w = canvas.width;
  const h = canvas.height;

  const sample = (x: number, y: number, c: number) => {
    const xx = Math.min(w - 1, Math.max(0, x));
    const yy = Math.min(h - 1, Math.max(0, y));
    return src[(yy * w + xx) * 4 + c];
  };

  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      for (let c = 0; c < 3; c++) {
        let acc = 0;
        let n = 0;
        for (let dy = -1; dy <= 1; dy++) {
          for (let dx = -1; dx <= 1; dx++) {
            acc += sample(x + dx, y + dy, c);
            n++;
          }
        }
        const blur = acc / n;
        const residual = src[i + c] - blur;
        const suppressed = src[i + c] - residual * 0.7;
        const checker = (x + y) % 2 === 0 ? 1 : -1;
        const adv = ((x * 13 + y * 7 + c) % 2 === 0 ? 1 : -1) * 2 * checker;
        dst[i + c] = Math.max(0, Math.min(255, Math.round(suppressed + adv)));
      }
      dst[i + 3] = 255;
    }
  }

  const originalUrl = canvas.toDataURL("image/png");
  ctx.putImageData(cloaked, 0, 0);
  const cloakedUrl = canvas.toDataURL("image/png");
  return { originalUrl, cloakedUrl, psnr: psnr(original.data, cloaked.data) };
}
