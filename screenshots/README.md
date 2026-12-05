# Screenshot source

`npm run screenshots` starts the React UI in Playwright WebKit and captures six sample screens in English and in Japanese (file names end with `-ja`) at 1152×760. Install the browser once with `npx playwright install webkit`. The command also needs `cwebp` on `PATH` for lossless WebP output. Browser binaries are downloaded only when that install command is run.

The sample backend lives in `mock.js`, which Playwright injects before the page loads. It contains only invented files and terminal output. The script fails if the UI calls an IPC command that the sample does not define or if the page raises an uncaught error. Neither file is imported by `src/` or included in `dist/`.

Screens are defined in `capture.mjs`: welcome, workspace, split editor and terminal, Problems and Output, tab groups, and Settings. Generated PNG and WebP files go to `screenshots/generated/`. This directory is ignored by Git. The images are a browser rendering of sample data and do not prove desktop behavior. The README and site images should be replaced from a released build in SS3, after the release.

To compare runs, calculate SHA-256 hashes of the generated files, run `npm run screenshots` again in the same environment, and compare the hashes. Keep the same Playwright version, WebKit build, OS, fonts, and display scale.
