import { renderDoctor, runDoctorChecks, terminalOnlyReady } from '../../core/doctor';

export function runDoctorCommand(): number {
  const checks = runDoctorChecks();
  console.log(renderDoctor(checks));
  return terminalOnlyReady(checks) ? 0 : 1;
}
