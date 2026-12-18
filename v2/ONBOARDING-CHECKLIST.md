# Onboarding: manual checklist

The step logic is unit-tested (`npm test`, `cargo test`). These checks need a real machine because they involve macOS permissions, a real second app, and assistive tech.

Preview the screens without the app: `npm run dev`, then open `http://localhost:1420/?mock=onboarding` (permission starts off and turns on a few seconds after "Open System Settings").

Reset to a fresh state: General, then **Show welcome again**. For a truly fresh macOS run, also remove the app (or the terminal) from System Settings, Privacy & Security, Accessibility.

## Fresh macOS user, permission off
- [ ] First launch opens the settings window on its own, on the Welcome step.
- [ ] Get started, then Skip for now on the API key step (no key saved). Home later still says what is missing.
- [ ] Permission step names the right app ("Terminal" from `npm run tauri dev`; "Sparkpen" from a packaged build).
- [ ] Open System Settings opens Privacy & Security, Accessibility.
- [ ] Turn the switch on: the screen changes within ~2 s without clicking anything.
- [ ] If it says "restart", Restart Sparkpen quits and reopens, and the welcome resumes on the **Hotkey** step (not Welcome).
- [ ] Continue stays disabled until the permission is applied.

## Quit in the middle
- [ ] Quit from the tray on step 4, launch again: the flow resumes on step 4.
- [ ] Back works from every step; Back on step 1 does not exist.

## Hotkey (default Ctrl+Option+Shift+G)
- [ ] Step 4 shows ⌃ ⌥ ⇧ G and the green "no common shortcut" line.
- [ ] Change shortcut, press Cmd+Shift+G: the clash warning appears and the button reads "Use anyway".
- [ ] Record a combination that includes Option (for example Ctrl+Option+K): it saves as `ctrl+alt+k`, not a symbol.
- [ ] A combination another app owns shows the error and keeps the old one.

## Try it for real
- [ ] The screen has no text box. Switch to TextEdit, type a sentence with a mistake, select it, press the hotkey.
- [ ] The text is fixed in TextEdit, and the onboarding window moves to "Nice. That was your first fix."
- [ ] Press the hotkey while the onboarding window itself is focused: nothing is pasted into it, and the practice box opens.
- [ ] The practice box fixes text without a permission and without changing the clipboard.
- [ ] A practice run alone does **not** stop the window opening at the next launch (only a real fix or Finish/Skip does).

## Finish and skip
- [ ] Finish: tray hint, Open at login switch works (check System Settings, General, Login Items).
- [ ] Done lands on Home. "Skip setup" from any step does the same, and the next launch does not open the window by itself.
- [ ] Home's status hero still lists anything that was skipped (API key, permission).
- [ ] General, Show welcome again restarts at Welcome.

## Appearance and accessibility
- [ ] Light and dark mode both read well at 440 x 720.
- [ ] System Settings, Accessibility, Reduce motion: the star stops spinning.
- [ ] Keyboard only: Tab reaches every control in order; focus moves to the heading on each new step.
- [ ] VoiceOver: step position is announced ("Step 3 of 6"), the permission status and "waiting for your first fix" changes are read out, the key fields have labels.

## Linux (X11)
- [ ] The Permission step is skipped, the dots show 5 steps, and the hotkey still works from another app.
