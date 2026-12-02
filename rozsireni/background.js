// Drive odkaz – rozšíření prohlížeče
// Přidá do nabídky pravého tlačítka na odkazech Google Drive položku
// „Zobrazit ve Finderu / v Průzkumníku“ a předá odkaz programu Drive odkaz
// v počítači (přes native messaging).

const HOST = 'studio.steezy.drive_odkaz';

const LINK_PATTERNS = [
  '*://drive.google.com/*',
  '*://docs.google.com/*',
  '*://www.google.com/url*',
  '*://google.com/url*',
];
const PAGE_PATTERNS = ['*://drive.google.com/*', '*://docs.google.com/*'];

async function setupMenus() {
  let os = 'win';
  try { os = (await chrome.runtime.getPlatformInfo()).os; } catch (e) { /* výchozí */ }
  const title = os === 'mac' ? 'Zobrazit ve Finderu' : 'Zobrazit v Průzkumníku';
  await chrome.contextMenus.removeAll();
  chrome.contextMenus.create({
    id: 'drive-odkaz-link',
    title,
    contexts: ['link'],
    targetUrlPatterns: LINK_PATTERNS,
  });
  chrome.contextMenus.create({
    id: 'drive-odkaz-page',
    title,
    contexts: ['page', 'frame'],
    documentUrlPatterns: PAGE_PATTERNS,
  });
}

chrome.runtime.onInstalled.addListener(setupMenus);
chrome.runtime.onStartup.addListener(setupMenus);

// Gmail a další služby obalují odkazy přesměrováním google.com/url?q=…
function unwrap(url) {
  try {
    const u = new URL(url);
    if (/(^|\.)google\.com$/.test(u.hostname) && u.pathname === '/url') {
      return u.searchParams.get('q') || u.searchParams.get('url') || url;
    }
  } catch (e) { /* ponech původní */ }
  return url;
}

async function flag(text, title) {
  try {
    await chrome.action.setBadgeBackgroundColor({ color: '#d93025' });
    await chrome.action.setBadgeText({ text });
    await chrome.action.setTitle({ title });
    if (text) setTimeout(() => chrome.action.setBadgeText({ text: '' }), 8000);
  } catch (e) { /* nevadí */ }
}

function reveal(url) {
  if (!url) return;
  url = unwrap(url);
  chrome.runtime.sendNativeMessage(HOST, { url }, () => {
    const err = chrome.runtime.lastError;
    if (err) {
      console.warn('Drive odkaz:', err.message);
      flag('!', 'Drive odkaz není v počítači nainstalovaný (nebo se nepodařilo ho spustit): ' + err.message);
    } else {
      flag('', 'Zobrazit tento soubor z Google Drive na disku');
    }
  });
}

chrome.contextMenus.onClicked.addListener((info) => {
  if (info.menuItemId === 'drive-odkaz-link') reveal(info.linkUrl);
  else reveal(info.frameUrl || info.pageUrl);
});

// Kliknutí na ikonu rozšíření = ukázat soubor z aktuálně otevřené záložky
chrome.action.onClicked.addListener((tab) => reveal(tab && tab.url));
