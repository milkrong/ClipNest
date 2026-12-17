export function platform({ userAgent, platform, maxTouchPoints, userAgentData }, hints = {}) {
  if (userAgentData?.mobile || /Mobile|Android|iPhone|iPad|iPod/i.test(userAgent)) return;
  const os = userAgentData?.platform || platform;
  const arch = hints.architecture;
  if (hints.bitness === '32') return;
  if (/^Mac/i.test(os) && !(maxTouchPoints > 1) && arch === 'arm') return 'mac';
  if (/^Win/i.test(os) && (arch ? arch === 'x86' : /Win64|x64/.test(userAgent))) return 'windows';
  if (/^Linux/i.test(os) && (arch ? arch === 'arm' && hints.bitness === '64' : /aarch64|arm64/i.test(platform))) return 'linux';
}

async function prioritize() {
  const hints = await navigator.userAgentData?.getHighEntropyValues?.(['architecture', 'bitness']).catch(() => ({}));
  const key = platform(navigator, hints);
  const link = key && document.getElementById(key);
  if (!link || document.querySelector('.downloads:focus-within, .downloads:active')) return;
  link.parentElement.prepend(link);
  link.classList.add('primary');
}

if (typeof document !== 'undefined') prioritize();
