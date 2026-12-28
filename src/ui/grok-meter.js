(() => {
  if (location.origin !== 'https://grok.com' || !/^\/dashboard\/?$/.test(location.pathname)) return null;
  const meter = document.querySelector('[aria-label="Weekly included usage"][aria-valuenow]');
  if (!meter) return null;
  const value = meter.getAttribute('aria-valuenow').trim();
  if (!value || !Number.isFinite(Number(value))) return null;
  const date = document.body.innerText.match(/Resets\s+(?:[A-Z][a-z]{2}\s+\d{1,2},|\d{1,2}\s+[A-Z][a-z]{2})\s+\d{4}\s+\(UTC\)/);
  return date ? [Number(value), date[0].replace(/\s+/g, ' ')] : null;
})()
