(() => {
  const { pathname, search, hash } = location;
  const explicit = pathname.match(/^\/(zh|en)\/?$/)?.[1];
  const requested = new URLSearchParams(search).get('lang')?.toLowerCase();
  const query = requested === 'zh-cn' ? 'zh' : requested;
  const choice = explicit || (['zh', 'en'].includes(query) ? query : null);
  let language = choice;
  try {
    if (choice) localStorage.setItem('clipnest-lang', choice);
    else language = localStorage.getItem('clipnest-lang');
  } catch {
    // Private browsing may disable storage.
  }
  if (!explicit && (language === 'zh' || (!language && /^zh/i.test(navigator.language)))) {
    location.replace('/zh/' + hash);
  }
})();
