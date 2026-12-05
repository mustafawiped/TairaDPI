import { useRef, useState } from 'react';
import { version } from '../package.json';
import { desktop } from './bridge';
import { MainScreen } from './MainScreen';
import { SettingsSheet } from './SettingsSheet';
import { SetupSheet } from './SetupSheet';
import { useEngine } from './useEngine';
import { view, type NoticeAction } from './view';

export default function App() {
  const engine = useEngine();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [setupOpen, setSetupOpen] = useState(false);
  // A closing sheet returns focus to its opener, or to the gear when the opener is gone.
  const gear = useRef<HTMLButtonElement>(null);
  // Session only: if the app reopens within the engine's first five minutes, the hint returns.
  const [hintDismissed, setHintDismissed] = useState(false);
  const mainView = view({
    desktop,
    snapshot: engine.snapshot,
    connectionError: engine.connectionError,
    actionError: engine.actionError,
    pending: engine.pending,
    hintDismissed,
  });
  const actions: Record<NoticeAction, () => void> = {
    dismissError: engine.dismissError,
    setup: () => setSetupOpen(true),
    restart: () => void engine.toggle(),
    settings: () => setSettingsOpen(true),
    dismissHint: () => setHintDismissed(true),
  };

  // Each sheet makes everything under it inert; the setup guide can open over settings.
  return (
    <div className="window">
      <div inert={settingsOpen || setupOpen}>
        <MainScreen
          view={mainView}
          gearRef={gear}
          onToggle={() => void engine.toggle()}
          onOpenSettings={() => setSettingsOpen(true)}
          onAction={(kind) => actions[kind]()}
        />
      </div>
      {settingsOpen && (
        <div inert={setupOpen}>
          <SettingsSheet
            engine={engine}
            version={version}
            onClose={() => setSettingsOpen(false)}
            onOpenSetup={() => setSetupOpen(true)}
            fallbackFocus={gear}
          />
        </div>
      )}
      {setupOpen && <SetupSheet onClose={() => setSetupOpen(false)} fallbackFocus={gear} />}
    </div>
  );
}
