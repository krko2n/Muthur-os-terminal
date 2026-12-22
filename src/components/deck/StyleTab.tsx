import { playSound } from '../../audio';
import { FONT_PRESETS, SOUND_PACKS, SYSTEM_LOADOUTS, THEME_PRESETS, getStatusColors, type InterfaceSettings } from '../../theme';
import { PaletteIcon, SoundIcon } from '../SystemIcons';
import { Button, Choice, FRAME, Section, Slider, Switch } from './ui';

interface TabProps {
  settings: InterfaceSettings;
  onSettingsChange: (patch: Partial<InterfaceSettings>) => void;
}

function Colours({ colours }: { colours: string[] }) {
  return (
    <span className="flex gap-[0.2em] shrink-0">
      {colours.map((colour, i) => <span key={i} className="w-[0.9em] h-[0.9em]" style={{ background: colour }} />)}
    </span>
  );
}

const CUSTOM_COLOURS = [
  ['accent', 'ACCENT'], ['background', 'BACKDROP'], ['panel', 'PANEL'], ['text', 'TEXT'], ['danger', 'ALERT'],
] as const;

export default function StyleTab({ settings, onSettingsChange }: TabProps) {
  const custom = settings.customTheme;
  const presetColours = { ...custom, enabled: false };
  const updateCustom = (patch: Partial<InterfaceSettings['customTheme']>) => onSettingsChange({ customTheme: { ...custom, ...patch } });

  return (
    <div className="grid grid-cols-[1.15fr_0.85fr] gap-[1.4em]">
      <div className="flex flex-col gap-[1.2em] min-w-0">
        <Section icon={<PaletteIcon size={14} />} title="COLOUR SCHEME">
          <div className="grid grid-cols-[repeat(auto-fill,minmax(11em,1fr))] gap-[0.5em]">
            {THEME_PRESETS.map((theme) => {
              const status = getStatusColors(theme);
              return (
                <Choice
                  key={theme.id}
                  title={theme.label}
                  active={settings.themeId === theme.id && !custom.enabled}
                  onClick={() => onSettingsChange({ themeId: theme.id, customTheme: presetColours })}
                >
                  <Colours colours={[theme.accent, status.warn, status.danger]} />
                </Choice>
              );
            })}
          </div>
        </Section>

        <Section icon={<PaletteIcon size={14} />} title="LOADOUTS">
          <Note />
          <div className="grid grid-cols-2 gap-[0.5em]">
            {SYSTEM_LOADOUTS.map((loadout) => {
              const { settings: parts } = loadout;
              const active = settings.themeId === parts.themeId && settings.soundPack === parts.soundPack
                && settings.bootPreset === parts.bootPreset && settings.terminalProfile === parts.terminalProfile;
              return (
                <Choice
                  key={loadout.id}
                  title={loadout.label}
                  body={loadout.description}
                  active={active}
                  onClick={() => {
                    onSettingsChange({ ...parts, customTheme: presetColours });
                    playSound('theme', 0.12);
                  }}
                />
              );
            })}
          </div>
        </Section>
      </div>

      <div className="flex flex-col gap-[1.2em] min-w-0">
        <Section title="TYPEFACE">
          <div className="grid grid-cols-2 gap-[0.5em]">
            {FONT_PRESETS.map((font) => (
              <button
                type="button"
                key={font.id}
                aria-pressed={settings.fontId === font.id}
                onClick={() => {
                  onSettingsChange({ fontId: font.id });
                  playSound('folder', 0.08);
                }}
                className={`px-[0.7em] py-[0.5em] text-[1em] truncate ${
                  settings.fontId === font.id ? 'border border-muthur-primary text-muthur-primary bg-[rgba(var(--color-r),var(--color-g),var(--color-b),0.1)]' : `${FRAME} text-muthur-secondary hover:border-muthur-primary`
                }`}
                style={{ fontFamily: font.display }}
              >
                {font.label}
              </button>
            ))}
          </div>
        </Section>

        <Section icon={<SoundIcon size={14} />} title="SOUND">
          <Switch on={settings.audioEnabled} title="INTERFACE SOUNDS" onClick={() => onSettingsChange({ audioEnabled: !settings.audioEnabled })} />
          <Slider label="VOLUME" value={settings.audioVolume} shown={`${Math.round(settings.audioVolume * 100)}%`} min={0} max={1} step={0.01} onChange={(audioVolume) => onSettingsChange({ audioVolume })} />
          <div className="grid grid-cols-2 gap-[0.5em]">
            {SOUND_PACKS.map((pack) => (
              <Choice key={pack.id} title={pack.label} body={pack.description} active={settings.soundPack === pack.id} onClick={() => onSettingsChange({ soundPack: pack.id })} />
            ))}
          </div>
          <div className="flex flex-wrap gap-[0.5em]">
            <Button onClick={() => playSound('keyboard', 0.18)}>TEST KEY</Button>
            <Button onClick={() => playSound('panels', 0.18)}>TEST PANEL</Button>
            <Button onClick={() => playSound('alarm', 0.18)}>TEST ALARM</Button>
          </div>
        </Section>

        <Section title="OWN COLOURS">
          <Switch on={custom.enabled} title="USE OWN COLOURS" onClick={() => updateCustom({ enabled: !custom.enabled })} />
          <div className="grid grid-cols-5 gap-[0.5em]">
            {CUSTOM_COLOURS.map(([key, label]) => (
              <label key={key} className="text-[0.82em] text-muthur-secondary opacity-85 text-center">
                <input type="color" value={custom[key]} onChange={(event) => updateCustom({ [key]: event.target.value, enabled: true })} className="block w-full h-[2.2em] mb-[0.3em] bg-transparent border-0" />
                {label}
              </label>
            ))}
          </div>
        </Section>
      </div>
    </div>
  );
}

function Note() {
  return <p className="text-[0.9em] text-muthur-secondary opacity-75">One click sets colours, typeface, sounds, layout and boot sequence together.</p>;
}
