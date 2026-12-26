import { useRef, useState } from 'react';
import { version } from '../package.json';
import { desktop } from './bridge';
import { useText } from './i18n/Language';
import { MainScreen } from './MainScreen';
import { SceneView } from './scene/SceneView';
import { useFlow } from './scene/useFlow';
import { SettingsSheet } from './SettingsSheet';
import { SetupSheet } from './SetupSheet';
import { TuningNotice } from './TuningNotice';
import { useEngine } from './useEngine';
import { view, type NoticeAction } from './view';

export default function App() {
  const engine = useEngine();
  const text = useText();
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [setupOpen, setSetupOpen] = useState(false);
  // A closing sheet returns focus to its opener, or to the gear when the opener is gone.
  const gear = useRef<HTMLButtonElement>(null);
  const mark = useRef<HTMLButtonElement>(null);
  // Null until the scene has tried to start.
  const [sceneLive, setSceneLive] = useState<boolean | null>(null);
  const flow = useFlow(engine.snapshot);
  // Session only: if the app reopens within the engine's first five minutes, the hint returns.
  const [hintDismissed, setHintDismissed] = useState(false);
  const mainView = view(
    {
      desktop,
      snapshot: engine.snapshot,
      connectionError: engine.connectionError,
      actionError: engine.actionError,
      pending: engine.pending,
      hintDismissed,
    },
    text,
  );
  const actions: Record<NoticeAction, () => void> = {
    dismissError: engine.dismissError,
    setup: () => setSetupOpen(true),
    restart: () => void engine.toggle(),
    settings: () => setSettingsOpen(true),
    dismissHint: () => setHintDismissed(true),
    tune: () => void engine.tune(),
  };

  // The message waits for the sheets to close.
  const tuningResult = settingsOpen || setupOpen ? null : engine.tuningResult;

  const sheetOpen = settingsOpen || setupOpen;

  // Each sheet makes everything under it inert; the setup guide can open over settings. An inert
  // layer also fades out, and the prism moves into the sheet's header.
  return (
    <div
      className="window"
      data-scene={sceneLive === null ? 'starting' : sceneLive ? 'live' : 'off'}
    >
      <SceneView
        mark={mainView.mark}
        step={mainView.progress?.step ?? 0}
        flow={flow}
        anchor={mark}
        docked={sheetOpen}
        onLive={setSceneLive}
      />
      <div className="layer" inert={sheetOpen || tuningResult !== null}>
        <MainScreen
          view={mainView}
          gearRef={gear}
          markRef={mark}
          onToggle={() => void engine.toggle()}
          onOpenSettings={() => setSettingsOpen(true)}
          onAction={(kind) => actions[kind]()}
        />
      </div>
      {settingsOpen && (
        <div className="layer" inert={setupOpen}>
          <SettingsSheet
            engine={engine}
            version={version}
            onClose={() => setSettingsOpen(false)}
            onOpenSetup={() => setSetupOpen(true)}
            fallbackFocus={gear}
          />
        </div>
      )}
      {tuningResult && (
        <TuningNotice
          result={tuningResult}
          onClose={engine.dismissTuningResult}
          returnFocus={gear}
        />
      )}
      {setupOpen && <SetupSheet onClose={() => setSetupOpen(false)} fallbackFocus={gear} />}
    </div>
  );
}
