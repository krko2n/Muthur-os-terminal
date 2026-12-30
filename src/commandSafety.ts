import rules from './security/command-risks.json';

export interface CommandRisk {
  pattern: RegExp;
  reason: string;
}

// One list for both editions: the terminal program (crates/muthur-core,
// command_safety.rs) reads the same file. Its regex engine has no lookahead.
export const COMMAND_RISK_RULES: CommandRisk[] = rules.map(({ pattern, reason }) => ({
  pattern: new RegExp(pattern, 'i'),
  reason,
}));

export function detectCommandRisks(command: string): string[] {
  const reasons = new Set<string>();
  for (const rule of COMMAND_RISK_RULES) {
    if (rule.pattern.test(command)) {
      reasons.add(rule.reason);
    }
  }
  return Array.from(reasons);
}

export function isDangerousCommand(command: string): boolean {
  return detectCommandRisks(command).length > 0;
}

/**
 * Prepares a command that the GUI types into the shell for the user to review.
 * Typed text only runs when the user presses Enter, so anything that would
 * press a key for them (a line break or another control character) is refused.
 * Returns null when the command is empty or not safe to type.
 */
export function toQueuedCommand(command: string): string | null {
  const trimmed = command.trim();
  if (!trimmed) return null;
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u0008\u000a-\u001f\u007f-\u009f]/.test(trimmed)) return null;
  return trimmed;
}
