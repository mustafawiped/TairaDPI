# TairaDPI — interface

26 December 2026. The single 360 × 600 screen is kept; the look was rebuilt around light. The desktop functions, the real engine state and the security boundaries do not change.

## Light scene

The logo is a glass prism standing on the connection. The beam coming from the left is the connection; the bright pieces on it are the packets. The scene shows what the text says, carries no information on its own and is hidden from screen readers.

| State | Scene |
| --- | --- |
| Off | The beam stops at the face of the prism; the prism is dark |
| Tuning | The arm of the method being tried lights up; failed arms stay short. Seven arms are the seven methods |
| On | The prism makes one turn, a wave spreads, the beam splits into seven arms. Every incoming packet splits in two |
| Problem | The light turns amber |

- The speed of the packets comes from the engine's `captured` counter. The pointer turns the prism slightly.
- When Settings or Setup opens, the prism glides to the header; its beam becomes the header's bottom line.
- The scene is in `src/scene`: a single triangle and a single WebGL 2 shader; there is no library, image file or worker.
- At most about 60 frames are drawn per second. Drawing stops while the window is hidden. While another window is in use, it stops 2.6 s after the last change; it does not keep the graphics card busy during a game.
- If WebGL 2 is missing or runs only in software, the logo button shows its own SVG drawing. If the graphics driver restarts, the scene is rebuilt at most three times.

## Window, components and colours

- The inner size of the window is 360 × 600. The window cannot be resized or maximised. Windows' dark title bar is used.
- The button, switch, selector, radio list, slider and collapsible sections are [Astryx](https://www.npmjs.com/package/@astryxdesign/core) components. The interface supports two languages, English and Turkish: the default is Turkish on a Turkish Windows and English otherwise, and it can be switched in Settings under "Language". The components' own texts come from the Astryx catalog (`src/themes/Look.tsx`).
- Colours, corners and durations are in `src/themes/taira.theme.ts`. After changing it, run `npm run theme`; the application loads the generated `taira.css` and `taira.js` files. No theme styles are generated at run time.
- The background is `#000000`, text `#ffffff`, secondary text `#a09ca9`. Purple `#8052ff` is only for "on" and "selected"; `#a789ff` is light purple and the focus ring. Amber `#ffb829` shows problems.
- Local Inter variable font. The status word is 60 px and its weight tells the state: 250 when off, 380 while tuning (50 px), 640 when on.

## Main screen

At the top is the 212 px logo button; it is a switch named "DPI bypass". It ignores the second click of a double-click and the repeats of a held Enter key. Below it are the status word and a one-line detail, then at most one notice and at most one action for that notice, and at the bottom three statuses: Bypass, DNS protection, Method. The gear at the top right opens Settings.

While the network is being measured, the word becomes "Tuning", the detail line names the method being tried ("Trying method 3 of 7.") and the seven marks below it advance. The button can be pressed to stop the measurement. When the measurement ends, a one-button box rising from under the prism gives the result and says that it can be reconfigured in Settings. The box appears once, and only for a measurement that this window saw; "OK" or Escape closes it, and focus moves to the gear.

## Settings and setup guide

- Settings opens in the same window; its sections arrive in sequence, and it closes instantly. Focus moves to the "Back" button.
- The content scrolls under the header and fades out before reaching it.
- If saving fails, the error appears directly under the header wherever the page has been scrolled to.
- The "Reconfigure" button is visible only with the Automatic method. Pressing it closes Settings; the progress is on the main screen.
- The TTL slider saves once, when the value is released.
- The "Setup" guide can open on top of Settings. The layers below the topmost page are inert and invisible.
- Escape closes only the topmost page. Focus returns to the control that opened the page; if that control no longer exists (for example, its notice is gone), it returns to the gear.

## Motion and accessibility

- If animations are turned off in Windows (`prefers-reduced-motion`), all animations and transitions are turned off; the scene draws a single still frame for each state.
- The whole interface can be used with the keyboard. The focus ring is always visible: `#a789ff`, 2 px.
- Text contrast is at least 4.5:1. Controls that are locked while saving do not drop focus; the lock is announced with `aria-disabled`.

## Resources and scope

Font and SVG files are local to the application; there are no remote resources or analytics. The run-time dependencies are React, the Tauri API, Astryx and StyleX. The production CSP was not widened: the single `<style>` element that Astryx wants to add for its tooltips is blocked. Those rules are only the fallback position for when the tooltip does not fit at the edge; a CSP message appears in the console. The communication/service/packet engine code is outside the scope of this design change.

The logo source is the `public/mark.svg` file. The logo button draws the four paths in this file as inline SVG; the tab icon uses the file directly. The Windows EXE, window and tray icons are generated from the same purple and white mark. To regenerate them with the Tauri CLI: `node node_modules/@tauri-apps/cli/tauri.js icon public/mark.svg --output .artifacts/generated-icons`. Of the generated files, only the counterparts of the existing desktop files in `src-tauri/icons` are copied into the project. The triangle faces use `#8052ff`, `#a789ff`, `#5431b3`; the letter T uses white.

## Visual check

On 26 December 2026 the new interface was checked with a simulated service in a Chromium browser pane.

- 360 × 600: Off, Tuning, On, the result box, No service, a failed save, Settings (with Advanced and About open) and Setup fitted without horizontal overflow. There is no horizontal overflow at 220 × 380 either.
- The production build was served with the application's own CSP header: the scene, theme and font loaded; there were no violations other than the single `<style>` block described above.
- Keyboard: the gear, Settings, method selection (arrow key) and the return of focus to the gear after Escape.
- With reduced motion the scene stayed still. With WebGL turned off, the SVG logo appeared.
- On an Intel UHD (integrated), drawing and reading back a 450 × 750 pixel frame took a median of 3.8 ms. Because this pane was hidden, frame smoothness was not measured.

## Check of the previous look

On 5 December 2026 a check was done in a Chromium browser pane against the Vite development server.

- 360 × 600: every main screen state fitted without scrolling and without horizontal overflow. Checked: Connecting, Off, Starting, On (including "On for 1 h 24 min"), Stopping, No service (two-line error), driver files could not be verified, Error, DNS fallback, a failed command and Preview.
- Settings opened with focus on the "Back" button; the Advanced and About sections opened. Setup opened on top of Settings. Escape closed the topmost page; focus returned first to the "Setup guide" button, then to the gear, and the focus ring was visible. Tab order on the main screen: gear, logo button, notice action.
- 288 × 480 (the equivalent of 125% text size in Windows): no horizontal overflow on the main screen or in Settings with two sections open. Vertical scrolling reaches the notice.
- There is a reduced motion rule. The page slid in 240 ms, the logo transitioned in 300 ms. No errors or warnings were seen in the console.

These checks do not replace native WebView2 validation.

To check again: `npm run test:frontend`, `npm run build`. For a new WebView package, `scripts/build.ps1 -SkipTests` uses the existing build/packaging path; it does not install or restart the service.
