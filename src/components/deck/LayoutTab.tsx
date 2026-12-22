import { LAYOUT_PRESETS, type InterfaceSettings, type LayoutPresetId } from '../../theme';
import { LayoutIcon } from '../SystemIcons';
import { Choice, Section, Slider, Switch } from './ui';

interface LayoutTabProps {
  settings: InterfaceSettings;
  deckSplit: number;
  onDeckSplitChange: (value: number) => void;
  onLayoutPresetChange: (id: LayoutPresetId) => void;
  onLayoutChange: (patch: Partial<InterfaceSettings['layout']>) => void;
  onSettingsChange: (patch: Partial<InterfaceSettings>) => void;
}

const SHADE = 'bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.25)]';

function Diagram({ layout }: { layout: InterfaceSettings['layout'] }) {
  return (
    <span className="w-[6em] h-[3.6em] shrink-0 flex flex-col gap-[2px]" aria-hidden>
      <span className="flex gap-[2px]" style={{ height: `${100 - layout.bottomHeight}%` }}>
        <span className={SHADE} style={{ width: `${layout.leftWidth}%` }} />
        <span className="flex-1 bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.5)]" />
        <span className={SHADE} style={{ width: `${layout.rightWidth}%` }} />
      </span>
      <span className="flex gap-[2px] flex-1">
        <span className={SHADE} style={{ width: `${layout.deckSplit}%` }} />
        <span className={`${SHADE} flex-1`} />
      </span>
    </span>
  );
}

export default function LayoutTab({ settings, deckSplit, onDeckSplitChange, onLayoutPresetChange, onLayoutChange, onSettingsChange }: LayoutTabProps) {
  const { layout } = settings;
  return (
    <div className="grid grid-cols-2 gap-[1.4em]">
      <Section icon={<LayoutIcon size={14} />} title="PANEL LAYOUT">
        <div className="grid gap-[0.5em]">
          {LAYOUT_PRESETS.filter((preset) => preset.id !== 'custom').map((preset) => (
            <Choice key={preset.id} title={preset.label} active={settings.layoutPreset === preset.id} onClick={() => onLayoutPresetChange(preset.id)}>
              <Diagram layout={preset.layout} />
            </Choice>
          ))}
        </div>
      </Section>
      <div className="flex flex-col gap-[1.2em] min-w-0">
        <Section title="FINE TUNING">
          <p className="text-[0.9em] text-muthur-secondary opacity-75">You can also drag the lines between the panels.</p>
          <Slider label="LEFT PANEL" value={layout.leftWidth} min={15} max={30} step={1} onChange={(leftWidth) => onLayoutChange({ leftWidth })} />
          <Slider label="RIGHT PANEL" value={layout.rightWidth} min={15} max={30} step={1} onChange={(rightWidth) => onLayoutChange({ rightWidth })} />
          <Slider label="BOTTOM PANELS" value={layout.bottomHeight} min={25} max={50} step={1} onChange={(bottomHeight) => onLayoutChange({ bottomHeight })} />
          <Slider label="FILE MANAGER WIDTH" value={deckSplit} min={25} max={65} step={1} onChange={onDeckSplitChange} />
        </Section>
        <Section title="EFFECTS">
          <Switch on={settings.performanceMode} title="PERFORMANCE MODE" body="No glow, no motion. Switches on by itself without a GPU." onClick={() => onSettingsChange({ performanceMode: !settings.performanceMode })} />
          <Switch on={settings.cinematicMode} title="CINEMATIC MODE" body="Stronger contrast, quieter cursor." onClick={() => onSettingsChange({ cinematicMode: !settings.cinematicMode })} />
        </Section>
      </div>
    </div>
  );
}
