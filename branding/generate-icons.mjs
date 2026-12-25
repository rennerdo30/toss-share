// Generates every icon in the project from the SVG files next to this script.
// Uses the image library that the documentation site already depends on:
//
//   npm --prefix docs ci && node branding/generate-icons.mjs

import { mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = dirname(here);
const sharp = createRequire(join(root, "docs/package.json"))("sharp");

const CANVAS = 1024;
/** Up to this size the simplified drawing is easier to recognize. */
const SMALL = 32;
const RENDER_DENSITY = 288;
/** Corner radius as a share of the icon's width. */
const CORNER = 0.225;
/** Apple's grid: the shape covers 824 of 1024 units, the rest is margin. */
const MACOS_SHAPE = 824 / CANVAS;
const WINDOWS_SIZES = [16, 20, 24, 32, 40, 48, 64, 256];
/** Android scales: density name and pixels per dp. */
const ANDROID_DENSITIES = { mdpi: 1, hdpi: 1.5, xhdpi: 2, xxhdpi: 3, xxxhdpi: 4 };
const ANDROID_ICON_DP = 48;
const ANDROID_LAYER_DP = 108;
/** Launchers may crop a layer down to the inner 66 of 108 dp. */
const ANDROID_GLYPH = 0.68;
const BACKGROUND = "#4F46E5";

const svg = async (name) => readFile(join(here, `${name}.svg`));
const icon = await svg("icon");
const iconSmall = await svg("icon-small");
const glyph = await svg("glyph");
const transparent = { r: 0, g: 0, b: 0, alpha: 0 };

const render = (source, size) =>
  sharp(source, { density: RENDER_DENSITY }).resize(size, size);

const square = (size) => render(size <= SMALL ? iconSmall : icon, size);

async function rounded(size, share = 1) {
  const inner = Math.round(size * share);
  const mask = Buffer.from(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${inner}" height="${inner}">` +
      `<rect width="${inner}" height="${inner}" rx="${inner * CORNER}"/></svg>`,
  );
  const shape = await square(inner)
    .composite([{ input: mask, blend: "dest-in" }])
    .png()
    .toBuffer();
  const before = Math.floor((size - inner) / 2);
  const after = size - inner - before;
  return sharp(shape)
    .extend({ top: before, left: before, bottom: after, right: after, background: transparent })
    .png()
    .toBuffer();
}

/** The drawing without its background. */
function foreground(source) {
  const text = source.toString().replace(/<rect width="1024" height="1024"[^>]*\/>/, "");
  return Buffer.from(text);
}

async function save(path, data) {
  const target = join(root, path);
  await mkdir(dirname(target), { recursive: true });
  await writeFile(target, data);
}

/** Packs PNG images into one .ico file. */
async function ico(sizes) {
  const images = await Promise.all(sizes.map((size) => rounded(size)));
  const HEADER = 6;
  const ENTRY = 16;
  const header = Buffer.alloc(HEADER + ENTRY * sizes.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  let offset = header.length;
  images.forEach((image, index) => {
    const at = HEADER + ENTRY * index;
    // A width or height of 0 stands for 256.
    header.writeUInt8(sizes[index] % 256, at);
    header.writeUInt8(sizes[index] % 256, at + 1);
    header.writeUInt16LE(1, at + 4);
    header.writeUInt16LE(32, at + 6);
    header.writeUInt32LE(image.length, at + 8);
    header.writeUInt32LE(offset, at + 12);
    offset += image.length;
  });
  return Buffer.concat([header, ...images]);
}

// macOS and iOS: keep the existing file names and sizes.
const macos = "flutter_app/macos/Runner/Assets.xcassets/AppIcon.appiconset";
const ios = "flutter_app/ios/Runner/Assets.xcassets/AppIcon.appiconset";
for (const [folder, draw] of [
  [macos, (size) => rounded(size, MACOS_SHAPE)],
  // iOS rounds the corners itself and does not accept transparency.
  [ios, (size) => square(size).flatten({ background: BACKGROUND }).png().toBuffer()],
]) {
  for (const file of await readdir(join(root, folder))) {
    if (!file.endsWith(".png") || file.startsWith(".")) continue;
    const { width } = await sharp(join(root, folder, file)).metadata();
    await save(`${folder}/${file}`, await draw(width));
  }
}

const windows = await ico(WINDOWS_SIZES);
await save("flutter_app/windows/runner/resources/app_icon.ico", windows);
await save("flutter_app/assets/tray_icon.ico", windows);

const res = "flutter_app/android/app/src/main/res";
for (const [density, scale] of Object.entries(ANDROID_DENSITIES)) {
  await save(`${res}/mipmap-${density}/ic_launcher.png`, await rounded(ANDROID_ICON_DP * scale));
  const layer = ANDROID_LAYER_DP * scale;
  for (const [name, source] of [
    ["ic_launcher_foreground", foreground(icon)],
    ["ic_launcher_monochrome", glyph],
  ]) {
    const inner = Math.round(layer * ANDROID_GLYPH);
    const drawing = await render(source, inner).png().toBuffer();
    const before = Math.floor((layer - inner) / 2);
    const after = layer - inner - before;
    const image = sharp(drawing).extend({
      top: before, left: before, bottom: after, right: after, background: transparent,
    });
    await save(`${res}/mipmap-${density}/${name}.png`, await image.png().toBuffer());
  }
}
await save(
  `${res}/mipmap-anydpi-v26/ic_launcher.xml`,
  `<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@color/ic_launcher_background" />
    <foreground android:drawable="@mipmap/ic_launcher_foreground" />
    <monochrome android:drawable="@mipmap/ic_launcher_monochrome" />
</adaptive-icon>
`,
);
await save(
  `${res}/values/ic_launcher_background.xml`,
  `<?xml version="1.0" encoding="utf-8"?>
<resources>
    <color name="ic_launcher_background">${BACKGROUND}</color>
</resources>
`,
);

// macOS tints the menu bar icon. Linux panels show it as it is, in color.
await save("flutter_app/assets/tray_icon.png", await render(glyph, 36).png().toBuffer());
await save("flutter_app/assets/tray_icon_color.png", await rounded(64));
await save("flutter_app/assets/logo.png", await rounded(192));

const logo = icon
  .toString()
  .replace('<rect width="1024" height="1024"', `<rect width="1024" height="1024" rx="${CANVAS * CORNER}"`)
  .replace(/\n\s*<!-- Full square[^\n]*/, "");
await save("docs/src/assets/logo.svg", logo);
await save("docs/public/logo.svg", logo);
console.log("Icons generated.");
