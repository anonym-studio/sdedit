# Screenshot source

`npm run screenshots` starts the React UI in Playwright WebKit and captures ten sample screens in English and in Japanese (file names end with `-ja`) at 1152×760. Install the browser once with `npx playwright install webkit`. The command also needs `cwebp` on `PATH` for lossless WebP output. Browser binaries are downloaded only when that install command is run.

The sample backend lives in `mock.js`, which Playwright injects before the page loads. It contains only invented files and terminal output. The script fails if the UI calls an IPC command that the sample does not define or if the page raises an uncaught error. Neither file is imported by `src/` or included in `dist/`.

Screens are defined in `capture.mjs`: welcome, workspace, split editor and terminals, Problems and Output, tab groups, Git Changes, Markdown preview, two color themes, and Settings. Generated PNG and WebP files go to `screenshots/generated/`. This directory is ignored by Git. The images are a browser rendering of sample data and do not prove desktop behavior. The README images in `assets/img/` and the site images in `site/assets/img/` are copies of these files, made from the source of the released version (SS3). Captions must say that they are browser renderings of sample data.

To compare runs, calculate SHA-256 hashes of the generated files, run `npm run screenshots` again in the same environment, and compare the hashes. Keep the same Playwright version, WebKit build, OS, fonts, and display scale.
