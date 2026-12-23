import { useState } from 'react';
import { playSound } from '../../audio';
import {
  BOOT_PRESETS, KEYBOARD_PRESETS, TERMINAL_PROFILES, exportInterfaceSettings, importInterfaceSettings, type InterfaceSettings,
} from '../../theme';
import { KeyboardIcon, StorageIcon, TerminalIcon } from '../SystemIcons';
import { Button, Choice, INPUT, Note, Section, Switch } from './ui';

interface SystemTabProps {
  settings: InterfaceSettings;
  onSettingsChange: (patch: Partial<InterfaceSettings>) => void;
  onReplaceSettings: (settings: InterfaceSettings) => void;
  onOpenPalette: () => void;
  onOpenShutdown: () => void;
}

/** Types a command into the shell and leaves Enter to the user. */
function queue(command: string) {
  window.dispatchEvent(new CustomEvent('terminal-command', { detail: { command } }));
}

export default function SystemTab({ settings, onSettingsChange, onReplaceSettings, onOpenPalette, onOpenShutdown }: SystemTabProps) {
  const [backup, setBackup] = useState('');
  const [message, setMessage] = useState('');

  const runExport = () => {
    const data = exportInterfaceSettings(settings);
    setBackup(data);
    navigator.clipboard?.writeText(data).then(() => setMessage('Copied to the clipboard.'), () => setMessage('Copy the text below.'));
    playSound('granted', 0.1);
  };
  const runImport = () => {
    const imported = importInterfaceSettings(backup);
    if (imported) onReplaceSettings(imported);
    setMessage(imported ? 'Settings restored.' : 'That is not a MUTHUR settings backup.');
    playSound(imported ? 'granted' : 'error', 0.1);
  };

  return (
    <div className="grid grid-cols-2 gap-[1.4em]">
      <div className="flex flex-col gap-[1.2em] min-w-0">
        <Section icon={<TerminalIcon size={14} />} title="TERMINAL TEXT">
          <div className="grid grid-cols-2 gap-[0.5em]">
            {TERMINAL_PROFILES.map((profile) => (
              <Choice key={profile.id} title={profile.label} body={`${profile.fontSize}px, ${profile.cursor} cursor`} active={settings.terminalProfile === profile.id} onClick={() => onSettingsChange({ terminalProfile: profile.id })} />
            ))}
          </div>
        </Section>
        <Section title="BOOT SEQUENCE">
          <div className="grid grid-cols-2 gap-[0.5em]">
            {BOOT_PRESETS.map((preset) => (
              <Choice key={preset.id} title={preset.label} body={preset.description} active={settings.bootPreset === preset.id} onClick={() => onSettingsChange({ bootPreset: preset.id })} />
            ))}
          </div>
        </Section>
        <Section title="OPEN TABS">
          <Switch
            on={settings.restoreTabs}
            title="REOPEN TABS AT START"
            body="Shells in their folders and web pages in their tabs. Programs are not started again. OFF also deletes the saved list."
            onClick={() => onSettingsChange({ restoreTabs: !settings.restoreTabs })}
          />
        </Section>
        <Section icon={<KeyboardIcon size={14} />} title="KEYBOARD PANEL">
          <div className="grid grid-cols-2 gap-[0.5em]">
            {KEYBOARD_PRESETS.map((preset) => (
              <Choice key={preset.id} title={preset.label} body={preset.description} active={settings.keyboardPreset === preset.id} onClick={() => onSettingsChange({ keyboardPreset: preset.id })} />
            ))}
          </div>
        </Section>
      </div>
      <div className="flex flex-col gap-[1.2em] min-w-0">
        <Section title="ACTIONS">
          <div className="grid grid-cols-2 gap-[0.5em]">
            <Choice title="COMMAND PALETTE" body="Find any action. Key: F1" onClick={onOpenPalette} />
            <Choice title="POWER" body="Shut down, restart or leave MUTHUR" onClick={onOpenShutdown} />
            <Choice title="FIRST-RUN SETUP" body="The one-page setup again" onClick={() => onSettingsChange({ firstRunComplete: false })} />
            <Choice title="CHECK THIS MACHINE" body="Types muthur doctor in the shell" onClick={() => queue('muthur doctor')} />
          </div>
          <Note>To update MUTHUR, run <span className="text-muthur-primary">make update</span> in the folder you cloned it into. Settings and scores are kept.</Note>
        </Section>
        <Section icon={<StorageIcon size={14} />} title="SETTINGS BACKUP" className="flex-1">
          <Note>Export copies all settings as text. To restore, paste that text here and choose Import.</Note>
          <textarea aria-label="Settings backup" value={backup} onChange={(event) => setBackup(event.target.value)} spellCheck={false} className={`${INPUT} h-[9em] resize-none text-[0.88em]`} />
          <div className="flex items-center gap-[0.6em]">
            <Button primary onClick={runExport}>EXPORT</Button>
            <Button onClick={runImport} disabled={!backup.trim()}>IMPORT</Button>
            <span className="text-[0.9em] text-muthur-secondary opacity-80">{message}</span>
          </div>
        </Section>
      </div>
    </div>
  );
}
