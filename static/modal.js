// ── Modal Controller for KeepUp (Clean Minimalist Aesthetics) ──────────────

let cachedWebhooks = [];

function setAdvancedHttpOptionsExpanded(expanded) {
  const toggle = document.getElementById('m-advanced-http-toggle');
  const content = document.getElementById('m-advanced-http-content');
  const chevron = document.getElementById('m-advanced-http-chevron');
  if (!toggle || !content) return;
  toggle.setAttribute('aria-expanded', expanded ? 'true' : 'false');
  content.classList.toggle('hidden', !expanded);
  if (chevron) chevron.classList.toggle('rotate-180', expanded);
}

function toggleAdvancedHttpOptions() {
  const toggle = document.getElementById('m-advanced-http-toggle');
  setAdvancedHttpOptionsExpanded(toggle?.getAttribute('aria-expanded') !== 'true');
}

function handleHttpMethodChange() {
  const method = document.getElementById('m-http-method')?.value?.toUpperCase() || 'GET';
  const bodyContainer = document.getElementById('m-http-body-container');
  const bodyField = document.getElementById('m-http-body');
  const supportsBody = ['POST', 'PUT', 'PATCH'].includes(method);
  if (bodyContainer) bodyContainer.classList.toggle('hidden', !supportsBody);
  if (!supportsBody && bodyField) bodyField.value = '';
}

function clearHttpHeaderRows() {
  const container = document.getElementById('m-http-headers');
  if (container) container.replaceChildren();
}

function addHttpHeaderRow(name = '', value = '') {
  const container = document.getElementById('m-http-headers');
  if (!container) return;
  const row = document.createElement('div');
  row.className = 'grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto] gap-2';

  const nameInput = document.createElement('input');
  nameInput.type = 'text';
  nameInput.autocomplete = 'off';
  nameInput.placeholder = 'Header name';
  nameInput.value = name;
  nameInput.dataset.httpHeaderName = 'true';
  nameInput.className = 'min-w-0 rounded-lg px-2.5 py-2 bg-black/40 border border-white/10 text-white font-mono text-[11px] focus:outline-none focus:ring-2 focus:ring-[#30d158]/40';

  const valueInput = document.createElement('input');
  valueInput.type = 'text';
  valueInput.autocomplete = 'off';
  valueInput.placeholder = 'Value';
  valueInput.value = value;
  valueInput.dataset.httpHeaderValue = 'true';
  valueInput.className = nameInput.className;

  const removeButton = document.createElement('button');
  removeButton.type = 'button';
  removeButton.title = 'Remove header';
  removeButton.setAttribute('aria-label', 'Remove header');
  removeButton.className = 'inline-flex h-9 w-9 items-center justify-center rounded-lg border border-white/10 bg-white/[0.03] text-white/50 hover:text-white hover:bg-white/[0.08] transition';
  removeButton.innerHTML = '<svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 24 24" stroke="currentColor" aria-hidden="true"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18 18 6M6 6l12 12"/></svg>';
  removeButton.addEventListener('click', () => row.remove());

  row.append(nameInput, valueInput, removeButton);
  container.appendChild(row);
}

function readHttpHeaderRows() {
  const headers = {};
  const seen = new Set();
  const rows = document.querySelectorAll('#m-http-headers > div');
  for (const row of rows) {
    const name = row.querySelector('[data-http-header-name]')?.value?.trim() || '';
    const value = row.querySelector('[data-http-header-value]')?.value ?? '';
    if (!name && !value.trim()) continue;
    if (!name || !value.trim()) return { error: 'Enter both a header name and value, or remove the empty row.' };
    const key = name.toLowerCase();
    if (seen.has(key)) return { error: `Header "${name}" is listed more than once.` };
    seen.add(key);
    headers[name] = value;
  }
  return { headers };
}

function hydrateHttpOptions(monitor) {
  const method = document.getElementById('m-http-method');
  const expected = document.getElementById('m-expected-status-codes');
  const body = document.getElementById('m-http-body');
  const keyword = document.getElementById('m-response-keyword');
  const matchMode = document.getElementById('m-keyword-match-mode');
  const followRedirects = document.getElementById('m-follow-redirects');
  const ignoreTls = document.getElementById('m-ignore-tls-errors');
  const degraded = document.getElementById('m-degraded-threshold-ms');

  if (method) method.value = (monitor.http_method || 'GET').toUpperCase();
  if (expected) expected.value = monitor.expected_status_codes || '200-299';
  if (body) body.value = monitor.http_body || '';
  if (keyword) keyword.value = monitor.response_keyword || '';
  if (matchMode) matchMode.value = monitor.keyword_match_mode || 'contains';
  if (followRedirects) followRedirects.checked = monitor.follow_redirects !== 0 && monitor.follow_redirects !== false;
  if (ignoreTls) ignoreTls.checked = monitor.ignore_tls_errors === 1 || monitor.ignore_tls_errors === true;
  if (degraded) degraded.value = monitor.degraded_threshold_ms ?? '';

  clearHttpHeaderRows();
  try {
    const headers = typeof monitor.http_headers_json === 'string'
      ? JSON.parse(monitor.http_headers_json || '{}')
      : (monitor.http_headers_json || {});
    if (headers && typeof headers === 'object' && !Array.isArray(headers)) {
      Object.entries(headers).forEach(([name, value]) => addHttpHeaderRow(name, String(value ?? '')));
    }
  } catch (_) {
    // Keep malformed legacy values visible through the advanced section without blocking the form.
  }
  handleHttpMethodChange();
}

function hasAdvancedHttpOptions(monitor) {
  let hasHeaders = false;
  try {
    const headers = typeof monitor.http_headers_json === 'string'
      ? JSON.parse(monitor.http_headers_json || '{}')
      : (monitor.http_headers_json || {});
    hasHeaders = headers && typeof headers === 'object' && Object.keys(headers).length > 0;
  } catch (_) {
    hasHeaders = Boolean(monitor.http_headers_json);
  }
  return (monitor.http_method || 'GET').toUpperCase() !== 'GET'
    || hasHeaders
    || Boolean(monitor.http_body)
    || (monitor.expected_status_codes || '200-299') !== '200-299'
    || Boolean(monitor.response_keyword)
    || (monitor.keyword_match_mode || 'contains') !== 'contains'
    || monitor.follow_redirects === 0
    || monitor.follow_redirects === false
    || monitor.ignore_tls_errors === 1
    || monitor.ignore_tls_errors === true
    || monitor.degraded_threshold_ms !== null && monitor.degraded_threshold_ms !== undefined;
}

window.toggleAdvancedHttpOptions = toggleAdvancedHttpOptions;
window.addHttpHeaderRow = addHttpHeaderRow;
window.handleHttpMethodChange = handleHttpMethodChange;

// Helper to resolve modal DOM elements
function getModalElements() {
  const backdrop = document.getElementById('modal-backdrop');
  const card = document.getElementById('modal-card');
  return { backdrop, card };
}

// ── Tab Switching ────────────────────────────────────────────────────────────

function switchModalTab(tab) {
  const btnMonitors = document.getElementById('tab-btn-monitors');
  const btnWebhooks = document.getElementById('tab-btn-webhooks');
  const formMonitor = document.getElementById('monitor-form');
  const formWebhook = document.getElementById('webhook-form');

  const activeClass =
    'flex-1 py-2 px-3 rounded-xl transition-all duration-200 bg-white dark:bg-white/10 text-neutral-900 dark:text-white shadow-sm font-semibold';
  const inactiveClass =
    'flex-1 py-2 px-3 rounded-xl transition-all duration-200 text-neutral-500 dark:text-white/50 hover:text-neutral-900 dark:hover:text-white';

  if (tab === 'monitors') {
    if (btnMonitors) btnMonitors.className = activeClass;
    if (btnWebhooks) btnWebhooks.className = inactiveClass;
    if (formMonitor) formMonitor.classList.remove('hidden');
    if (formWebhook) formWebhook.classList.add('hidden');
  } else {
    if (btnWebhooks) btnWebhooks.className = activeClass;
    if (btnMonitors) btnMonitors.className = inactiveClass;
    if (formWebhook) formWebhook.classList.remove('hidden');
    if (formMonitor) formMonitor.classList.add('hidden');
    if (typeof fetchWebhooksForModal === 'function') fetchWebhooksForModal();
  }
}

// ── Show / Close Animations ──────────────────────────────────────────────────

function showModal() {
  const { backdrop, card } = getModalElements();
  if (!backdrop || !card) return;

  backdrop.classList.remove('hidden');
  // Trigger smooth scale & opacity transition
  requestAnimationFrame(() => {
    card.classList.remove('scale-95', 'opacity-0');
    card.classList.add('scale-100', 'opacity-100');
  });
}

function closeModal() {
  const { backdrop, card } = getModalElements();
  if (!backdrop || !card) return;

  card.classList.remove('scale-100', 'opacity-100');
  card.classList.add('scale-95', 'opacity-0');

  setTimeout(() => {
    backdrop.classList.add('hidden');
  }, 200);
}

function toggleDomainWarningInput() {
  const expiryEl = document.getElementById('m-domain-expiry');
  const container = document.getElementById('m-domain-warning-container');
  if (!expiryEl || !container) return;
  if (expiryEl.checked) {
    container.classList.remove('hidden');
  } else {
    container.classList.add('hidden');
  }
}
window.toggleDomainWarningInput = toggleDomainWarningInput;

function toggleSslWarningInput() {
  const sslEl = document.getElementById('m-ssl');
  const container = document.getElementById('m-ssl-warning-container');
  if (!sslEl || !container) return;
  if (sslEl.checked) {
    container.classList.remove('hidden');
  } else {
    container.classList.add('hidden');
  }
}
window.toggleSslWarningInput = toggleSslWarningInput;

function sanitizeDomainTarget(target) {
  let s = (target || '').trim();
  if (s.includes('://')) {
    s = s.split('://')[1];
  } else if (s.startsWith('//')) {
    s = s.slice(2);
  }
  s = s.split('/')[0];
  s = s.split('?')[0];
  s = s.split('#')[0];
  if (s.includes('@')) {
    s = s.split('@').pop();
  }
  if (s.includes(':')) {
    s = s.split(':')[0];
  }
  return s.trim().replace(/\.+$/, '').toLowerCase();
}
window.sanitizeDomainTarget = sanitizeDomainTarget;

function validateUrlInput(input) {
  const indicator = document.getElementById('url-validation-indicator');
  if (!indicator) return;
  const val = (input?.value || '').trim();
  const type = (document.getElementById('m-type')?.value || 'http').toLowerCase();

  if (type === 'expiry') {
    if (!val) {
      indicator.innerHTML = `<span class="w-1.5 h-1.5 rounded-full bg-white/30"></span><span class="text-white/40">DOMAIN / HOST</span>`;
      return;
    }
    const clean = sanitizeDomainTarget(val);
    const domainRegex = /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)*$/i;
    if (clean && (clean === 'localhost' || (clean.includes('.') && domainRegex.test(clean)))) {
      indicator.innerHTML = `<span class="w-1.5 h-1.5 rounded-full bg-[#30d158]"></span><span class="text-[#30d158] font-semibold">VALID DOMAIN</span>`;
    } else {
      indicator.innerHTML = `<span class="w-1.5 h-1.5 rounded-full bg-amber-400"></span><span class="text-amber-400">ENTER FQDN / HOST</span>`;
    }
    return;
  }

  if (!val) {
    indicator.innerHTML = `<span class="w-1.5 h-1.5 rounded-full bg-white/30"></span><span class="text-white/40">HTTP / HTTPS</span>`;
    return;
  }
  try {
    const parsed = new URL(val);
    if (parsed.protocol === 'http:' || parsed.protocol === 'https:') {
      indicator.innerHTML = `<span class="w-1.5 h-1.5 rounded-full bg-[#30d158]"></span><span class="text-[#30d158] font-semibold">${parsed.protocol.toUpperCase().replace(':', '')} VALID</span>`;
    } else {
      indicator.innerHTML = `<span class="w-1.5 h-1.5 rounded-full bg-[#ff453a]"></span><span class="text-[#ff453a]">INVALID PROTOCOL</span>`;
    }
  } catch (_) {
    if (val.startsWith('http://') || val.startsWith('https://')) {
      indicator.innerHTML = `<span class="w-1.5 h-1.5 rounded-full bg-amber-400"></span><span class="text-amber-400">INCOMPLETE</span>`;
    } else {
      indicator.innerHTML = `<span class="w-1.5 h-1.5 rounded-full bg-[#ff453a]"></span><span class="text-[#ff453a]">MISSING PROTOCOL</span>`;
    }
  }
}
window.validateUrlInput = validateUrlInput;

function handleMonitorTypeChange(type) {
  const t = (type || 'http').toLowerCase();
  const urlLabel = document.getElementById('m-url-label');
  const urlInput = document.getElementById('m-url');
  const urlIndicator = document.getElementById('url-validation-indicator');
  const urlDesc = document.getElementById('m-url-desc');
  const tcpFields = document.getElementById('m-tcp-fields');
  const dnsFields = document.getElementById('m-dns-fields');
  const expiryFields = document.getElementById('m-expiry-fields');
  const timingFields = document.getElementById('m-timing-fields');
  const advancedHttpOptions = document.getElementById('m-advanced-http-options');
  const httpSecurityOptions = document.getElementById('m-http-security-options');

  const domainExpiryEl = document.getElementById('m-domain-expiry');
  const domainLabel = document.getElementById('m-domain-expiry-label') || domainExpiryEl?.closest('label');
  const domainLockBadge = document.getElementById('m-domain-lock-badge');
  const domainWarningContainer = document.getElementById('m-domain-warning-container');

  const sslEl = document.getElementById('m-ssl');
  const sslLabel = document.getElementById('m-ssl-label') || sslEl?.closest('label');
  const sslLockBadge = document.getElementById('m-ssl-lock-badge');
  const sslWarningContainer = document.getElementById('m-ssl-warning-container');

  if (t === 'expiry') {
    if (urlLabel) urlLabel.textContent = 'Target Domain / Host';
    if (urlInput) urlInput.placeholder = 'e.g. example.com or api.example.com';
    if (urlIndicator) {
      urlIndicator.classList.remove('hidden');
      validateUrlInput(urlInput);
    }
    if (urlDesc) urlDesc.textContent = 'Accepts bare domain names or HTTPS endpoints';
    if (tcpFields) tcpFields.classList.add('hidden');
    if (dnsFields) dnsFields.classList.add('hidden');
    if (expiryFields) expiryFields.classList.remove('hidden');
    if (timingFields) timingFields.classList.add('hidden');
    if (httpSecurityOptions) httpSecurityOptions.classList.remove('hidden');
    if (advancedHttpOptions) advancedHttpOptions.classList.add('hidden');

    // Auto-activate & disable lock state for expiry toggles
    if (domainExpiryEl) {
      domainExpiryEl.checked = true;
      domainExpiryEl.disabled = true;
    }
    if (domainLabel) {
      domainLabel.classList.remove('cursor-pointer');
      domainLabel.classList.add('cursor-not-allowed', 'opacity-70');
      domainLabel.title = 'Required for SSL & Domain Expiry monitor type';
    }
    if (domainLockBadge) domainLockBadge.classList.remove('hidden');
    if (domainWarningContainer) domainWarningContainer.classList.add('hidden');

    if (sslEl) {
      sslEl.checked = true;
      sslEl.disabled = true;
    }
    if (sslLabel) {
      sslLabel.classList.remove('cursor-pointer');
      sslLabel.classList.add('cursor-not-allowed', 'opacity-70');
      sslLabel.title = 'Required for SSL & Domain Expiry monitor type';
    }
    if (sslLockBadge) sslLockBadge.classList.remove('hidden');
    if (sslWarningContainer) sslWarningContainer.classList.add('hidden');

  } else {
    // Unlock toggles for all other monitor types
    if (domainExpiryEl) {
      domainExpiryEl.disabled = false;
    }
    if (domainLabel) {
      domainLabel.classList.remove('cursor-not-allowed', 'opacity-70');
      domainLabel.classList.add('cursor-pointer');
      domainLabel.removeAttribute('title');
    }
    if (domainLockBadge) domainLockBadge.classList.add('hidden');
    toggleDomainWarningInput();

    if (sslEl) {
      sslEl.disabled = false;
    }
    if (sslLabel) {
      sslLabel.classList.remove('cursor-not-allowed', 'opacity-70');
      sslLabel.classList.add('cursor-pointer');
      sslLabel.removeAttribute('title');
    }
    if (sslLockBadge) sslLockBadge.classList.add('hidden');
    toggleSslWarningInput();

    if (t === 'tcp') {
      if (urlLabel) urlLabel.textContent = 'Host / IP Address';
      if (urlInput) urlInput.placeholder = 'e.g. db.example.com or 192.168.1.100';
      if (urlIndicator) urlIndicator.classList.add('hidden');
      if (urlDesc) urlDesc.textContent = 'Target hostname or IP address without protocol';
      if (tcpFields) tcpFields.classList.remove('hidden');
      if (dnsFields) dnsFields.classList.add('hidden');
      if (expiryFields) expiryFields.classList.add('hidden');
      if (timingFields) timingFields.classList.remove('hidden');
      if (httpSecurityOptions) httpSecurityOptions.classList.add('hidden');
      if (advancedHttpOptions) advancedHttpOptions.classList.add('hidden');
    } else if (t === 'dns') {
      if (urlLabel) urlLabel.textContent = 'Domain / Hostname';
      if (urlInput) urlInput.placeholder = 'e.g. example.com or one.one.one.one';
      if (urlIndicator) urlIndicator.classList.add('hidden');
      if (urlDesc) urlDesc.textContent = 'Target domain name to resolve via DNS queries';
      if (tcpFields) tcpFields.classList.add('hidden');
      if (dnsFields) dnsFields.classList.remove('hidden');
      if (expiryFields) expiryFields.classList.add('hidden');
      if (timingFields) timingFields.classList.remove('hidden');
      if (httpSecurityOptions) httpSecurityOptions.classList.add('hidden');
      if (advancedHttpOptions) advancedHttpOptions.classList.add('hidden');
    } else if (t === 'ping') {
      if (urlLabel) urlLabel.textContent = 'Target Host / IP Address';
      if (urlInput) urlInput.placeholder = 'e.g. 8.8.8.8 or router.local';
      if (urlIndicator) urlIndicator.classList.add('hidden');
      if (urlDesc) urlDesc.textContent = 'Target host or IPv4/IPv6 address to probe via ICMP ping';
      if (tcpFields) tcpFields.classList.add('hidden');
      if (dnsFields) dnsFields.classList.add('hidden');
      if (expiryFields) expiryFields.classList.add('hidden');
      if (timingFields) timingFields.classList.remove('hidden');
      if (httpSecurityOptions) httpSecurityOptions.classList.add('hidden');
      if (advancedHttpOptions) advancedHttpOptions.classList.add('hidden');
    } else {
      // http
      if (urlLabel) urlLabel.textContent = 'Target URL';
      if (urlInput) urlInput.placeholder = 'https://api.example.com/health';
      if (urlIndicator) urlIndicator.classList.remove('hidden');
      if (urlDesc) urlDesc.textContent = 'Accepts standard HTTPS or HTTP endpoints with custom ports';
      if (tcpFields) tcpFields.classList.add('hidden');
      if (dnsFields) dnsFields.classList.add('hidden');
      if (expiryFields) expiryFields.classList.add('hidden');
      if (timingFields) timingFields.classList.remove('hidden');
      if (httpSecurityOptions) httpSecurityOptions.classList.remove('hidden');
      if (advancedHttpOptions) advancedHttpOptions.classList.remove('hidden');
      if (urlInput) validateUrlInput(urlInput);
    }
  }
}
window.handleMonitorTypeChange = handleMonitorTypeChange;

// ── Open Modals with Dynamic Data ────────────────────────────────────────────

function openEditMonitorModal(data) {
  let monitor = null;
  if (typeof data === 'string') {
    monitor = (window.allMonitors || []).find((m) => m.id === data);
  } else if (data && typeof data === 'object') {
    monitor = data;
  }

  const title = document.getElementById('modal-title');
  const subtitle = document.getElementById('modal-subtitle');
  const submitBtn = document.getElementById('save-monitor-btn');

  if (monitor) {
    if (title) title.innerText = `Edit Monitor: ${monitor.name}`;
    if (subtitle) subtitle.innerText = `Updating target configuration and health check telemetry for ${monitor.url}`;
    if (submitBtn) submitBtn.innerText = 'Save Changes';

    document.getElementById('edit-monitor-id').value = monitor.id;
    const typeSelect = document.getElementById('m-type');
    const checkType = monitor.check_type || 'http';
    if (typeSelect) typeSelect.value = checkType;
    handleMonitorTypeChange(checkType);

    document.getElementById('m-name').value = monitor.name;
    document.getElementById('m-url').value = monitor.url;
    const portEl = document.getElementById('m-port');
    if (portEl) portEl.value = monitor.port || '';
    const dnsTypeEl = document.getElementById('m-dns-record-type');
    if (dnsTypeEl) dnsTypeEl.value = monitor.dns_record_type || 'A';
    const dnsExpEl = document.getElementById('m-dns-expected-value');
    if (dnsExpEl) dnsExpEl.value = monitor.dns_expected_value || '';

    document.getElementById('m-interval').value = monitor.check_interval_secs;
    document.getElementById('m-timeout').value = monitor.timeout_secs;
    const retriesEl = document.getElementById('monitor-max-retries') || document.getElementById('m-retries');
    if (retriesEl) retriesEl.value = (monitor.max_retries !== undefined && monitor.max_retries !== null) ? monitor.max_retries : 3;
    document.getElementById('m-active').checked = monitor.is_active === 1;
    document.getElementById('m-public').checked = monitor.is_public === 1;

    const domainExpiryEl = document.getElementById('m-domain-expiry');
    const domainWarningDaysEl = document.getElementById('m-domain-warning-days');
    if (domainExpiryEl) {
      if (checkType === 'expiry') {
        domainExpiryEl.checked = true;
        domainExpiryEl.disabled = true;
      } else {
        domainExpiryEl.checked = monitor.check_domain_expiry === 1 || monitor.check_domain_expiry === true;
        domainExpiryEl.disabled = false;
        toggleDomainWarningInput();
      }
    }
    if (domainWarningDaysEl) {
      domainWarningDaysEl.value = monitor.domain_warning_days || 30;
    }

    const sslEl = document.getElementById('m-ssl');
    const sslWarningDaysEl = document.getElementById('m-ssl-warning-days');
    if (sslEl) {
      if (checkType === 'expiry') {
        sslEl.checked = true;
        sslEl.disabled = true;
      } else {
        sslEl.checked = monitor.check_ssl === 1 || monitor.check_ssl === true;
        sslEl.disabled = false;
        toggleSslWarningInput();
      }
    }
    if (sslWarningDaysEl) {
      sslWarningDaysEl.value = monitor.ssl_warning_days || 30;
    }
    const expiryThresholdEl = document.getElementById('m-expiry-threshold-days');
    if (expiryThresholdEl) {
      expiryThresholdEl.value = monitor.expiry_threshold_days || 30;
    }
    hydrateHttpOptions(monitor);
    setAdvancedHttpOptionsExpanded(checkType === 'http' && hasAdvancedHttpOptions(monitor));
    const urlInput = document.getElementById('m-url');
    if (urlInput) validateUrlInput(urlInput);
    loadMonitorChannelsChecklist(monitor.id);
  } else {
    if (title) title.innerText = 'Add New Monitor';
    if (subtitle) subtitle.innerText = 'Configure synthetic HTTP/TCP probes, SLA thresholds, and alert routing';
    if (submitBtn) submitBtn.innerText = 'Create Monitor';

    document.getElementById('edit-monitor-id').value = '';
    const form = document.getElementById('monitor-form');
    if (form) form.reset();
    clearHttpHeaderRows();
    setAdvancedHttpOptionsExpanded(false);
    const typeSelect = document.getElementById('m-type');
    if (typeSelect) typeSelect.value = 'http';
    handleMonitorTypeChange('http');
    const portEl = document.getElementById('m-port');
    if (portEl) portEl.value = '';
    const dnsTypeEl = document.getElementById('m-dns-record-type');
    if (dnsTypeEl) dnsTypeEl.value = 'A';
    const dnsExpEl = document.getElementById('m-dns-expected-value');
    if (dnsExpEl) dnsExpEl.value = '';

    document.getElementById('m-interval').value = 60;
    document.getElementById('m-timeout').value = 5;
    const createRetriesEl = document.getElementById('monitor-max-retries') || document.getElementById('m-retries');
    if (createRetriesEl) createRetriesEl.value = 3;
    document.getElementById('m-active').checked = true;
    document.getElementById('m-public').checked = true;

    const domainExpiryEl = document.getElementById('m-domain-expiry');
    const domainWarningDaysEl = document.getElementById('m-domain-warning-days');
    if (domainExpiryEl) {
      domainExpiryEl.checked = false;
      toggleDomainWarningInput();
    }
    if (domainWarningDaysEl) {
      domainWarningDaysEl.value = 30;
    }

    const sslEl = document.getElementById('m-ssl');
    const sslWarningDaysEl = document.getElementById('m-ssl-warning-days');
    if (sslEl) {
      sslEl.checked = false;
      toggleSslWarningInput();
    }
    if (sslWarningDaysEl) {
      sslWarningDaysEl.value = 30;
    }
    const expiryThresholdEl = document.getElementById('m-expiry-threshold-days');
    if (expiryThresholdEl) {
      expiryThresholdEl.value = 30;
    }
    handleHttpMethodChange();
    const urlInput = document.getElementById('m-url');
    if (urlInput) validateUrlInput(urlInput);
    loadMonitorChannelsChecklist(null);
  }

  showModal();
}

function openCloneMonitorModal(monitor, channelIds = []) {
  if (!monitor) return;

  const title = document.getElementById('modal-title');
  const subtitle = document.getElementById('modal-subtitle');
  const submitBtn = document.getElementById('save-monitor-btn');

  if (title) title.innerText = `Clone Monitor: ${monitor.name || 'Target'}`;
  if (subtitle) subtitle.innerText = `Creating an independent replica pre-configured from ${monitor.name || 'target'}`;
  if (submitBtn) submitBtn.innerText = 'Create Monitor';

  // Crucial: Clear edit ID so submitting creates a brand new monitor
  const idEl = document.getElementById('edit-monitor-id');
  if (idEl) idEl.value = '';
  const form = document.getElementById('monitor-form');
  if (form) form.reset();
  clearHttpHeaderRows();
  setAdvancedHttpOptionsExpanded(false);

  const nameEl = document.getElementById('m-name');
  if (nameEl) nameEl.value = monitor.name ? `${monitor.name} (Copy)` : 'New Monitor (Copy)';

  const typeSelect = document.getElementById('m-type');
  const checkType = monitor.check_type || 'http';
  if (typeSelect) typeSelect.value = checkType;
  handleMonitorTypeChange(checkType);

  const urlEl = document.getElementById('m-url');
  if (urlEl) urlEl.value = monitor.url || '';

  const portEl = document.getElementById('m-port');
  if (portEl) portEl.value = monitor.port || '';

  const dnsTypeEl = document.getElementById('m-dns-record-type');
  if (dnsTypeEl) dnsTypeEl.value = monitor.dns_record_type || 'A';

  const dnsExpEl = document.getElementById('m-dns-expected-value');
  if (dnsExpEl) dnsExpEl.value = monitor.dns_expected_value || '';

  const intervalEl = document.getElementById('m-interval');
  if (intervalEl) intervalEl.value = monitor.check_interval_secs || 60;

  const timeoutEl = document.getElementById('m-timeout');
  if (timeoutEl) timeoutEl.value = monitor.timeout_secs || 5;

  const retriesEl = document.getElementById('monitor-max-retries') || document.getElementById('m-retries');
  if (retriesEl) retriesEl.value = monitor.max_retries || 3;

  const activeEl = document.getElementById('m-active');
  if (activeEl) activeEl.checked = monitor.is_active === 1 || monitor.is_active === true;

  const publicEl = document.getElementById('m-public');
  if (publicEl) publicEl.checked = monitor.is_public === 1 || monitor.is_public === true;

  const domainExpiryEl = document.getElementById('m-domain-expiry');
  const domainWarningDaysEl = document.getElementById('m-domain-warning-days');
  if (domainExpiryEl) {
    if (checkType === 'expiry') {
      domainExpiryEl.checked = true;
      domainExpiryEl.disabled = true;
    } else {
      domainExpiryEl.checked = monitor.check_domain_expiry === 1 || monitor.check_domain_expiry === true;
      domainExpiryEl.disabled = false;
      toggleDomainWarningInput();
    }
  }
  if (domainWarningDaysEl) {
    domainWarningDaysEl.value = monitor.domain_warning_days || 30;
  }

  const sslEl = document.getElementById('m-ssl');
  const sslWarningDaysEl = document.getElementById('m-ssl-warning-days');
  if (sslEl) {
    if (checkType === 'expiry') {
      sslEl.checked = true;
      sslEl.disabled = true;
    } else {
      sslEl.checked = monitor.check_ssl === 1 || monitor.check_ssl === true;
      sslEl.disabled = false;
      toggleSslWarningInput();
    }
  }
  if (sslWarningDaysEl) {
    sslWarningDaysEl.value = monitor.ssl_warning_days || 30;
  }

  const expiryThresholdEl = document.getElementById('m-expiry-threshold-days');
  if (expiryThresholdEl) {
    expiryThresholdEl.value = monitor.expiry_threshold_days || 30;
  }

  hydrateHttpOptions(monitor);
  setAdvancedHttpOptionsExpanded(checkType === 'http' && hasAdvancedHttpOptions(monitor));

  if (urlEl) validateUrlInput(urlEl);

  loadMonitorChannelsChecklist(channelIds);
  showModal();
}
window.openCloneMonitorModal = openCloneMonitorModal;

function openEditWebhookModal(data) {
  const webhookModal = document.getElementById('webhook-modal');
  if (webhookModal) {
    let webhook = null;
    if (typeof data === 'string') {
      webhook = cachedWebhooks.find((w) => w.id === data);
    } else if (data && typeof data === 'object') {
      webhook = data;
    }
    populateWebhookForm(webhook);
    webhookModal.classList.remove('hidden');
    return;
  }
  if (typeof openCreateChannelModal === 'function') {
    openCreateChannelModal();
  }
}
window.openEditWebhookModal = openEditWebhookModal;

function closeWebhookModal() {
  const webhookModal = document.getElementById('webhook-modal');
  if (webhookModal) webhookModal.classList.add('hidden');
}
window.closeWebhookModal = closeWebhookModal;

function toggleTemplateMode() {
  const isDefaultEl = document.getElementById('w-use-default');
  const previewSection = document.getElementById('default-template-preview');
  const customSection = document.getElementById('custom-template-section');

  if (!isDefaultEl || !previewSection || !customSection) return;

  const isDefault = isDefaultEl.checked;
  if (isDefault) {
    previewSection.classList.remove('hidden');
    customSection.classList.add('hidden');
    updateTemplatePreview();
  } else {
    previewSection.classList.add('hidden');
    customSection.classList.remove('hidden');
  }
}

function updateTemplatePreview() {
  const providerEl = document.getElementById('w-provider');
  const card = document.getElementById('template-preview-card');
  if (!providerEl || !card) return;

  const provider = (providerEl.value || 'discord').toLowerCase();

  if (provider === 'discord') {
    card.innerHTML = `
      <div class="border-l-4 border-[#30d158] bg-[#202225]/90 rounded-r-xl p-3 space-y-2 font-sans shadow-md">
        <div class="font-semibold text-white text-xs flex items-center gap-1.5">
          <span>🟢</span> <span>API Service is UP</span>
        </div>
        <div class="grid grid-cols-2 gap-2 text-[11px] text-neutral-300">
          <div><strong class="text-neutral-400 block text-[10px] uppercase font-mono">Service</strong> API Service</div>
          <div><strong class="text-neutral-400 block text-[10px] uppercase font-mono">Status</strong> UP</div>
          <div class="col-span-2"><strong class="text-neutral-400 block text-[10px] uppercase font-mono">Target URL</strong> https://api.example.com/health</div>
          <div><strong class="text-neutral-400 block text-[10px] uppercase font-mono">Latency</strong> 45 ms</div>
          <div><strong class="text-neutral-400 block text-[10px] uppercase font-mono">HTTP Status</strong> 200</div>
        </div>
        <div class="text-[10px] text-neutral-400 pt-1.5 border-t border-white/5 font-mono flex items-center justify-between">
          <span>KeepUp Uptime Monitor</span>
          <span>Today at 18:30</span>
        </div>
      </div>
    `;
  } else if (provider === 'slack') {
    card.innerHTML = `
      <div class="bg-[#1a1d21]/90 rounded-xl p-3 space-y-2.5 font-sans border border-slate-800 shadow-md">
        <div class="font-bold text-white text-xs flex items-center gap-1.5">
          <span>:white_check_mark:</span> <span>API Service is UP</span>
        </div>
        <div class="grid grid-cols-2 gap-2 text-[11px] text-neutral-300">
          <div><span class="font-bold text-neutral-400 block text-[10px] uppercase font-mono">Monitor</span> API Service</div>
          <div><span class="font-bold text-neutral-400 block text-[10px] uppercase font-mono">Status</span> UP</div>
          <div class="col-span-2"><span class="font-bold text-neutral-400 block text-[10px] uppercase font-mono">Target URL</span> https://api.example.com/health</div>
          <div><span class="font-bold text-neutral-400 block text-[10px] uppercase font-mono">Response Time</span> 45 ms</div>
        </div>
        <div class="text-[10px] text-neutral-400 pt-1.5 border-t border-white/5 italic">Sent by KeepUp uptime monitor</div>
      </div>
    `;
  } else {
    card.innerHTML = `
      <pre class="text-[11px] text-emerald-600 dark:text-emerald-400 overflow-x-auto leading-relaxed font-mono p-1">{
  "event": "monitor.status_change",
  "monitor_id": "mon_01a...",
  "monitor_name": "API Service",
  "target_url": "https://api.example.com/health",
  "status": "UP",
  "response_time_ms": 45,
  "http_status": 200,
  "timestamp": "2026-10-30T18:30:00Z"
}</pre>
    `;
  }
}

function populateWebhookForm(webhook) {
  const title = document.getElementById('modal-title');
  const subtitle = document.getElementById('modal-subtitle');
  const submitBtn = document.getElementById('save-webhook-btn');
  const testBtn = document.getElementById('test-webhook-btn');

  if (webhook) {
    if (title) title.innerText = 'Edit Webhook Channel';
    if (subtitle) subtitle.innerText = `Update alert channel for "${webhook.name}"`;
    if (submitBtn) submitBtn.innerText = 'Save Webhook';

    const idEl = document.getElementById('edit-webhook-id');
    const nameEl = document.getElementById('w-name');
    const providerEl = document.getElementById('w-provider');
    const urlEl = document.getElementById('w-url');
    const enabledEl = document.getElementById('w-enabled');
    const notifyResolveEl = document.getElementById('w-notify-resolve');
    const useDefaultEl = document.getElementById('w-use-default');
    const templateEl = document.getElementById('w-template');

    if (idEl) idEl.value = webhook.id;
    if (nameEl) nameEl.value = webhook.name;
    if (providerEl) providerEl.value = (webhook.provider || 'discord').toLowerCase();
    if (urlEl) urlEl.value = webhook.url;

    const isEnabled = webhook.is_enabled === 1 || webhook.is_enabled === true;
    if (enabledEl) enabledEl.checked = isEnabled;

    const notifyResolve =
      webhook.notify_on_resolve !== 0 &&
      webhook.notify_on_resolve !== false;
    if (notifyResolveEl) notifyResolveEl.checked = notifyResolve;

    const useDefault =
      webhook.use_default_template !== 0 &&
      webhook.use_default_template !== false;
    if (useDefaultEl) useDefaultEl.checked = useDefault;
    if (templateEl) templateEl.value = webhook.message_template || '';
  } else {
    if (title) title.innerText = 'Notifications & Webhooks';
    if (subtitle) subtitle.innerText = 'Dispatch instant alerts to Discord, Slack, or generic webhooks';
    if (submitBtn) submitBtn.innerText = 'Add Webhook';

    const idEl = document.getElementById('edit-webhook-id');
    const form = document.getElementById('webhook-form');
    const enabledEl = document.getElementById('w-enabled');
    const notifyResolveEl = document.getElementById('w-notify-resolve');
    const useDefaultEl = document.getElementById('w-use-default');
    const templateEl = document.getElementById('w-template');

    if (idEl) idEl.value = '';
    if (form) form.reset();
    if (enabledEl) enabledEl.checked = true;
    if (notifyResolveEl) notifyResolveEl.checked = true;
    if (useDefaultEl) useDefaultEl.checked = true;
    if (templateEl) templateEl.value = '';
  }

  // Ensure test notification button is always active and usable
  if (testBtn) {
    testBtn.disabled = false;
    testBtn.classList.remove('opacity-50', 'cursor-not-allowed');
  }

  toggleTemplateMode();
}

function resetWebhookForm() {
  populateWebhookForm(null);
}

// ── Form Submissions ─────────────────────────────────────────────────────────

async function handleMonitorSubmit(e) {
  if (e && typeof e.preventDefault === 'function') {
    e.preventDefault();
  }
  const id = document.getElementById('edit-monitor-id')?.value || '';
  const submitBtn = document.getElementById('save-monitor-btn');
  const originalText = id ? 'Save Changes' : 'Create Target';
  if (submitBtn) {
    submitBtn.disabled = true;
    submitBtn.innerText = id ? 'Saving...' : 'Creating...';
  }

  const domainExpiryEl = document.getElementById('m-domain-expiry');
  const domainWarningDaysEl = document.getElementById('m-domain-warning-days');
  const sslEl = document.getElementById('m-ssl');
  const sslWarningDaysEl = document.getElementById('m-ssl-warning-days');
  const expiryThresholdEl = document.getElementById('m-expiry-threshold-days');

  const channelCheckboxes = document.querySelectorAll('input[name="monitor-channel"]:checked');
  const channel_ids = Array.from(channelCheckboxes).map((cb) => cb.value);

  const check_type = document.getElementById('m-type')?.value || 'http';
  let port = null;
  if (check_type === 'tcp') {
    const pVal = parseInt(document.getElementById('m-port')?.value || '');
    port = isNaN(pVal) ? null : pVal;
  }
  let dns_record_type = null;
  let dns_expected_value = null;
  if (check_type === 'dns') {
    dns_record_type = document.getElementById('m-dns-record-type')?.value || 'A';
    const expVal = document.getElementById('m-dns-expected-value')?.value?.trim() || '';
    dns_expected_value = expVal ? expVal : null;
  }

  let targetUrl = document.getElementById('m-url')?.value?.trim() || '';
  if (check_type === 'expiry') {
    targetUrl = sanitizeDomainTarget(targetUrl);
    const urlInput = document.getElementById('m-url');
    if (urlInput) urlInput.value = targetUrl;
  }

  const headerRows = readHttpHeaderRows();
  if (headerRows.error) {
    showToast({ title: 'Invalid HTTP Header', message: headerRows.error, type: 'error' });
    if (submitBtn) {
      submitBtn.disabled = false;
      submitBtn.innerText = originalText;
    }
    return;
  }
  const httpMethod = document.getElementById('m-http-method')?.value || 'GET';
  const requestBody = ['POST', 'PUT', 'PATCH'].includes(httpMethod.toUpperCase())
    ? (document.getElementById('m-http-body')?.value || '')
    : '';
  const degradedValue = document.getElementById('m-degraded-threshold-ms')?.value?.trim() || '';

  const isExpiry = check_type === 'expiry';
  const payload = {
    name: document.getElementById('m-name')?.value?.trim() || '',
    url: targetUrl,
    check_interval_secs: isExpiry ? 43200 : parseInt(document.getElementById('m-interval')?.value || '60'),
    timeout_secs: parseInt(document.getElementById('m-timeout')?.value || '5'),
    max_retries: parseInt((document.getElementById('monitor-max-retries') || document.getElementById('m-retries'))?.value || '3', 10),
    is_active: document.getElementById('m-active') ? document.getElementById('m-active').checked : true,
    is_public: document.getElementById('m-public') ? document.getElementById('m-public').checked : true,
    check_domain_expiry: isExpiry || (check_type === 'http' && domainExpiryEl ? domainExpiryEl.checked : false),
    domain_warning_days: isExpiry && expiryThresholdEl ? parseInt(expiryThresholdEl.value || '30') : (domainWarningDaysEl ? parseInt(domainWarningDaysEl.value || '30') : 30),
    check_ssl: isExpiry || (check_type === 'http' && sslEl ? sslEl.checked : false),
    ssl_warning_days: isExpiry && expiryThresholdEl ? parseInt(expiryThresholdEl.value || '30') : (sslWarningDaysEl ? parseInt(sslWarningDaysEl.value || '30') : 30),
    expiry_threshold_days: expiryThresholdEl ? parseInt(expiryThresholdEl.value || '30') : 30,
    channel_ids,
    check_type,
    port,
    dns_record_type,
    dns_expected_value,
    http_method: httpMethod,
    http_headers_json: Object.keys(headerRows.headers).length ? JSON.stringify(headerRows.headers) : null,
    http_body: requestBody || null,
    expected_status_codes: document.getElementById('m-expected-status-codes')?.value?.trim() || '200-299',
    response_keyword: document.getElementById('m-response-keyword')?.value?.trim() || null,
    keyword_match_mode: document.getElementById('m-keyword-match-mode')?.value || 'contains',
    follow_redirects: document.getElementById('m-follow-redirects')?.checked ?? true,
    ignore_tls_errors: document.getElementById('m-ignore-tls-errors')?.checked ?? false,
    degraded_threshold_ms: degradedValue ? parseInt(degradedValue, 10) : null,
  };

  try {
    const url = id ? `/api/monitors/${id}` : '/api/v1/monitors';
    const method = id ? 'PUT' : 'POST';

    const res = await apiFetch(url, {
      method,
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });

    if (res && res.ok) {
      closeModal();
      showToast({
        title: id ? 'Target Updated' : 'Target Created',
        message: id
          ? `Target "${payload.name}" updated (re-armed scheduler)`
          : `Target "${payload.name}" created`,
        type: 'success',
      });
      if (typeof fetchDashboardData === 'function') {
        fetchDashboardData();
      }
    } else if (res && res.status !== 401 && res.status !== 429) {
      const err = await res.json().catch(() => ({}));
      showToast({
        title: 'Save Failed',
        message: err.error || 'Failed to save monitor target',
        type: 'error',
      });
    }
  } catch (err) {
    // Already handled by apiFetch
  } finally {
    if (submitBtn) {
      submitBtn.disabled = false;
      submitBtn.innerText = originalText;
    }
  }
}

// ── Notification Channels Multi-Select Checklist in Monitor Form ─────────────

async function loadMonitorChannelsChecklist(monitorIdOrSelectedIds) {
  const container = document.getElementById('monitor-channels-checklist');
  if (!container) return;

  container.innerHTML = `<div class="text-[11px] text-neutral-500 dark:text-white/40 italic">Loading channels...</div>`;

  try {
    let channels = window.cachedChannels || [];
    if (!channels.length) {
      const res = await apiFetch('/api/admin/channels');
      if (res && res.ok) {
        channels = await res.json();
        window.cachedChannels = channels;
      }
    }

    if (!channels || !channels.length) {
      container.innerHTML = `<div class="text-[11px] text-neutral-500 dark:text-white/40 italic">No channels configured yet. Click "+ Create New Channel" above.</div>`;
      return;
    }

    let selectedIds = new Set();
    if (Array.isArray(monitorIdOrSelectedIds)) {
      selectedIds = new Set(monitorIdOrSelectedIds);
    } else if (typeof monitorIdOrSelectedIds === 'string' && monitorIdOrSelectedIds) {
      const res = await apiFetch(`/api/admin/monitors/${monitorIdOrSelectedIds}/channels`);
      if (res && res.ok) {
        const ids = await res.json();
        selectedIds = new Set(ids);
      }
    } else {
      // For new monitor, pre-select default channels
      channels.forEach((c) => {
        if (c.is_default) selectedIds.add(c.id);
      });
    }

    container.innerHTML = channels
      .map((c) => {
        const isChecked = selectedIds.has(c.id);
        const typeBadge = (c.type || 'webhook').toUpperCase();
        return `
        <label class="flex items-center justify-between p-2 rounded-xl bg-white/5 hover:bg-white/10 border border-white/5 transition cursor-pointer select-none">
          <div class="flex items-center gap-2.5 min-w-0">
            <input type="checkbox" name="monitor-channel" value="${c.id}" ${isChecked ? 'checked' : ''} class="w-4 h-4 rounded border-white/20 text-[#30d158] bg-black/40 focus:ring-0 cursor-pointer accent-[#30d158]">
            <span class="text-white font-medium text-xs truncate">${escapeHtml(c.name)}</span>
            <span class="text-[10px] text-white/40 uppercase font-mono">(${typeBadge})</span>
          </div>
          ${c.is_default ? '<span class="text-[9px] px-1.5 py-0.5 rounded bg-white/10 text-white/50 font-mono">DEFAULT</span>' : ''}
        </label>
      `;
      })
      .join('');
  } catch (err) {
    container.innerHTML = `<div class="text-[11px] text-rose-400">Failed to load channels checklist.</div>`;
  }
}
window.loadMonitorChannelsChecklist = loadMonitorChannelsChecklist;

function openCreateChannelInline() {
  if (typeof openCreateChannelModal === 'function') {
    openCreateChannelModal(true);
  }
}
window.openCreateChannelInline = openCreateChannelInline;

async function submitWebhookForm(e) {
  if (e && typeof e.preventDefault === 'function') {
    e.preventDefault();
  }

  const idEl = document.getElementById('edit-webhook-id');
  const id = idEl ? idEl.value.trim() : '';
  const submitBtn = document.getElementById('save-webhook-btn');
  const originalText = id ? 'Save Webhook' : 'Add Webhook';

  if (submitBtn) {
    submitBtn.disabled = true;
    submitBtn.innerText = id ? 'Saving...' : 'Adding...';
  }

  try {
    const name = (document.getElementById('w-name')?.value || '').trim();
    const provider = (document.getElementById('w-provider')?.value || 'discord').toLowerCase();
    const url = (document.getElementById('w-url')?.value || '').trim();
    const isEnabled = document.getElementById('w-enabled') ? document.getElementById('w-enabled').checked : true;
    const notifyResolve = document.getElementById('w-notify-resolve') ? document.getElementById('w-notify-resolve').checked : true;
    const useDefault = document.getElementById('w-use-default') ? document.getElementById('w-use-default').checked : true;
    const customTemplateVal = (document.getElementById('w-template')?.value || '').trim();

    if (!name || !url) {
      showToast({
        title: 'Validation Error',
        message: 'Name and endpoint URL are required.',
        type: 'warning',
      });
      return;
    }

    const payload = {
      name,
      provider,
      url,
      is_enabled: isEnabled,
      use_default_template: useDefault,
      notify_on_resolve: notifyResolve,
      message_template: useDefault ? null : (customTemplateVal || null),
    };

    const endpoint = id ? `/api/webhooks/${id}` : '/api/webhooks';
    const method = id ? 'PUT' : 'POST';

    const res = await apiFetch(endpoint, {
      method,
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });

    if (res && (res.ok || res.status === 201)) {
      closeModal();
      showToast({
        title: id ? 'Webhook Updated' : 'Webhook Added',
        message: id
          ? `Webhook "${payload.name}" updated successfully`
          : `Webhook "${payload.name}" registered successfully`,
        type: 'success',
      });

      if (typeof fetchDashboardData === 'function') {
        fetchDashboardData();
      }
      if (typeof fetchWebhooksForModal === 'function') {
        fetchWebhooksForModal();
      }
    } else if (res && res.status !== 401 && res.status !== 429) {
      const err = await res.json().catch(() => ({}));
      showToast({
        title: 'Save Failed',
        message: err.error || 'Failed to save webhook.',
        type: 'error',
      });
    }
  } catch (err) {
    showToast({
      title: 'Submission Error',
      message: err.message || 'An error occurred while saving webhook.',
      type: 'error',
    });
  } finally {
    if (submitBtn) {
      submitBtn.disabled = false;
      submitBtn.innerText = originalText;
    }
  }
}

// ── Test Webhook Action ──────────────────────────────────────────────────────

async function testWebhook(e) {
  if (e && typeof e.preventDefault === 'function') {
    e.preventDefault();
  }

  const testBtn = document.getElementById('test-webhook-btn');
  let originalHtml = '';
  if (testBtn) {
    originalHtml = testBtn.innerHTML;
    testBtn.disabled = true;
    testBtn.innerHTML = `
      <svg class="w-4 h-4 animate-spin text-[#0a84ff]" fill="none" viewBox="0 0 24 24">
        <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle>
        <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8v8H4z"></path>
      </svg>
      <span>Testing...</span>
    `;
  }

  try {
    const url = (document.getElementById('w-url')?.value || '').trim();
    const provider = (document.getElementById('w-provider')?.value || 'discord').toLowerCase();
    const useDefault = document.getElementById('w-use-default') ? document.getElementById('w-use-default').checked : true;
    const templateVal = (document.getElementById('w-template')?.value || '').trim();

    if (!url) {
      showToast({
        title: 'Endpoint Required',
        message: 'Enter a webhook endpoint URL before sending a test notification.',
        type: 'warning',
      });
      return;
    }

    const payload = {
      url,
      provider,
      use_default_template: useDefault,
      message_template: useDefault ? null : (templateVal || null),
    };

    const res = await apiFetch('/api/webhooks/test', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });

    if (res) {
      const data = await res.json().catch(() => ({}));
      if (res.ok) {
        showToast({
          title: 'Notification Delivered',
          message: data.message || 'Test notification delivered successfully.',
          type: 'success',
        });
      } else {
        showToast({
          title: 'Delivery Failed',
          message: data.error || 'Failed to send test payload to webhook.',
          type: 'warning',
        });
      }
    }
  } catch (err) {
    showToast({
      title: 'Test Failed',
      message: err.message || 'Network error while dispatching test payload.',
      type: 'error',
    });
  } finally {
    if (testBtn) {
      testBtn.disabled = false;
      testBtn.innerHTML = originalHtml;
    }
  }
}

// ── Webhook List in Modal ────────────────────────────────────────────────────

async function fetchWebhooksForModal() {
  const listContainer = document.getElementById('modal-webhooks-list');
  if (!listContainer) return;

  try {
    const res = await apiFetch('/api/webhooks');
    if (res && res.ok) {
      cachedWebhooks = await res.json();
      if (cachedWebhooks.length === 0) {
        listContainer.innerHTML = `
          <div class="text-[11px] text-neutral-500 dark:text-neutral-400 text-center py-2">
            No webhook channels configured yet. Fill out the form above to add one.
          </div>
        `;
        return;
      }

      listContainer.innerHTML = cachedWebhooks
        .map((w) => {
          const isEnabled = w.is_enabled === 1 || w.is_enabled === true;
          const providerBadge =
            w.provider.toLowerCase() === 'discord'
              ? 'bg-indigo-500/10 text-indigo-600 dark:text-indigo-400 border-indigo-500/20'
              : w.provider.toLowerCase() === 'slack'
              ? 'bg-amber-500/10 text-amber-600 dark:text-amber-400 border-amber-500/20'
              : 'bg-emerald-500/10 text-emerald-600 dark:text-emerald-400 border-emerald-500/20';

          return `
          <div class="flex items-center justify-between p-2 rounded-xl bg-black/[0.03] dark:bg-black/40 border border-black/5 dark:border-white/10 hover:border-black/10 dark:hover:border-white/20 transition">
            <div class="min-w-0 pr-2">
              <div class="flex items-center gap-1.5">
                <span class="font-medium text-neutral-900 dark:text-white text-xs truncate">${escapeHtml(w.name)}</span>
                <span class="px-1.5 py-0.5 rounded text-[10px] uppercase font-mono border ${providerBadge}">${escapeHtml(w.provider)}</span>
                ${!isEnabled ? '<span class="text-[10px] text-rose-600 dark:text-rose-400 font-medium">(Disabled)</span>' : ''}
              </div>
              <div class="text-[10px] text-neutral-500 dark:text-neutral-400 truncate max-w-xs font-mono">${escapeHtml(w.url)}</div>
            </div>
            <div class="flex items-center gap-1 shrink-0">
              <button type="button" data-modal-action="edit-webhook" data-id="${escapeHtml(w.id)}" class="text-xs text-neutral-600 hover:text-neutral-900 dark:text-neutral-400 dark:hover:text-white px-2 py-1 rounded hover:bg-black/5 dark:hover:bg-white/10 transition">Edit</button>
              <button type="button" data-modal-action="delete-webhook" data-id="${escapeHtml(w.id)}" class="text-xs text-rose-600 hover:text-rose-700 dark:text-rose-400 dark:hover:text-rose-300 px-2 py-1 rounded hover:bg-rose-500/10 transition">Delete</button>
            </div>
          </div>
        `;
        })
        .join('');
    }
  } catch (err) {
    console.error('Error fetching webhooks:', err);
  }
}

async function deleteWebhook(id, name) {
  if (!confirm(`Delete alert webhook "${name}"?`)) return;

  try {
    const res = await apiFetch(`/api/webhooks/${id}`, { method: 'DELETE' });
    if (res && res.ok) {
      showToast({
        title: 'Webhook Removed',
        message: `Webhook "${name}" deleted successfully`,
        type: 'success',
      });
      if (document.getElementById('edit-webhook-id').value === id) {
        resetWebhookForm();
      }
      fetchWebhooksForModal();
    } else if (res && res.status !== 401 && res.status !== 429) {
      showToast({
        title: 'Delete Failed',
        message: 'Failed to delete webhook',
        type: 'error',
      });
    }
  } catch (err) {
    // Already handled by apiFetch
  }
}

// ── Global Listeners for Modal (Backdrop & Escape Key) ───────────────────────

// ── Multi-Status Pages Controller ──────────────────────────────────────────

let cachedStatusPages = [];

async function openStatusPagesModal() {
  const backdrop = document.getElementById('status-pages-modal-backdrop');
  const card = document.getElementById('status-pages-modal-card');
  if (!backdrop || !card) return;

  switchStatusPageTab('list');
  backdrop.classList.remove('hidden');
  requestAnimationFrame(() => {
    card.classList.remove('scale-95', 'opacity-0');
    card.classList.add('scale-100', 'opacity-100');
  });

  await fetchStatusPagesList();
}

function closeStatusPagesModal() {
  const backdrop = document.getElementById('status-pages-modal-backdrop');
  const card = document.getElementById('status-pages-modal-card');
  if (!backdrop || !card) return;

  card.classList.remove('scale-100', 'opacity-100');
  card.classList.add('scale-95', 'opacity-0');
  setTimeout(() => {
    backdrop.classList.add('hidden');
  }, 200);
}

function switchStatusPageTab(tab) {
  const tabList = document.getElementById('sp-tab-list');
  const tabForm = document.getElementById('sp-tab-form');
  const viewList = document.getElementById('sp-view-list');
  const viewForm = document.getElementById('sp-edit-form');

  if (!tabList || !tabForm || !viewList || !viewForm) return;

  if (tab === 'list') {
    tabList.className = 'flex-1 py-1.5 px-3 rounded-xl transition-all duration-200 bg-white/10 text-white font-semibold shadow-sm';
    tabForm.className = 'flex-1 py-1.5 px-3 rounded-xl transition-all duration-200 text-white/50 hover:text-white';
    viewList.classList.remove('hidden');
    viewForm.classList.add('hidden');
  } else {
    tabForm.className = 'flex-1 py-1.5 px-3 rounded-xl transition-all duration-200 bg-white/10 text-white font-semibold shadow-sm';
    tabList.className = 'flex-1 py-1.5 px-3 rounded-xl transition-all duration-200 text-white/50 hover:text-white';
    viewForm.classList.remove('hidden');
    viewList.classList.add('hidden');
  }
}

async function fetchStatusPagesList() {
  const container = document.getElementById('sp-pages-table-container');
  if (!container) return;

  try {
    const res = await (window.apiFetch || fetch)('/api/admin/status-pages');
    if (!res.ok) {
      const err = await res.json().catch(() => ({}));
      container.innerHTML = `<div class="p-6 text-center text-[#ff453a] text-xs">${escapeHtml(err.error || 'Failed to load status pages')}</div>`;
      return;
    }

    cachedStatusPages = await res.json();
    renderStatusPagesList(cachedStatusPages);
  } catch (err) {
    container.innerHTML = `<div class="p-6 text-center text-[#ff453a] text-xs">Network error loading status pages</div>`;
  }
}

function renderStatusPagesList(pages) {
  const container = document.getElementById('sp-pages-table-container');
  if (!container) return;

  if (pages.length === 0) {
    container.innerHTML = `
      <div class="p-8 text-center text-white/40 text-xs glass-card rounded-2xl">
        No status pages found.
      </div>
    `;
    return;
  }

  container.innerHTML = pages
    .map((p) => {
      const isDefault = p.slug === 'default';
      const pageUrl = isDefault ? '/status' : `/status/${encodeURIComponent(p.slug)}`;
      return `
        <div class="flex items-center justify-between p-3.5 rounded-2xl bg-white/5 border border-white/5 hover:border-white/10 transition">
          <div class="min-w-0 flex-1 pr-3">
            <div class="flex items-center gap-2">
              <span class="font-semibold text-white text-sm truncate">${escapeHtml(p.title)}</span>
              ${isDefault ? '<span class="text-[9px] font-mono uppercase bg-[#30d158]/20 text-[#30d158] px-2 py-0.5 rounded-full border border-[#30d158]/30">Default</span>' : ''}
              ${p.is_public === 0 ? '<span class="text-[9px] font-mono uppercase bg-white/10 text-white/50 px-1.5 py-0.5 rounded-md">Private</span>' : ''}
            </div>
            <div class="flex items-center gap-2 text-xs text-white/50 mt-1 font-mono">
              <a href="${pageUrl}" target="_blank" class="hover:text-[#0a84ff] hover:underline flex items-center gap-1">
                <span>/status/${escapeHtml(p.slug)}</span>
                <svg class="w-3 h-3 shrink-0" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M10 6H6a2 2 0 00-2 2v10a2 2 0 002 2h10a2 2 0 002-2v-4M14 4h6m0 0v6m0-6L10 14"/></svg>
              </a>
              <span>•</span>
              <span>${p.monitor_count} monitor${p.monitor_count === 1 ? '' : 's'}</span>
            </div>
            ${p.description ? `<p class="text-[11px] text-white/40 truncate mt-1">${escapeHtml(p.description)}</p>` : ''}
          </div>
          <div class="flex items-center gap-1.5 shrink-0">
            <button type="button" data-modal-action="edit-status-page" data-id="${escapeHtml(p.slug)}" class="px-2.5 py-1.5 rounded-lg bg-white/5 hover:bg-white/10 text-white/80 hover:text-white text-xs font-medium transition" title="Edit status page and monitor assignments">
              Edit
            </button>
            ${!isDefault ? `
              <button type="button" data-modal-action="delete-status-page" data-id="${escapeHtml(p.slug)}" class="px-2.5 py-1.5 rounded-lg bg-white/5 hover:bg-[#ff453a]/20 text-white/50 hover:text-[#ff453a] text-xs font-medium transition" title="Delete status page">
                Delete
              </button>
            ` : ''}
          </div>
        </div>
      `;
    })
    .join('');
}

function updateStatusPageSeoPreview() {
  const isPublicEl = document.getElementById('sp-is-public');
  const allowIndexingEl = document.getElementById('sp-allow-indexing');
  const slugEl = document.getElementById('sp-slug');
  const titleEl = document.getElementById('sp-title');
  const descEl = document.getElementById('sp-desc');
  const metaTitleEl = document.getElementById('sp-meta-title');
  const metaDescEl = document.getElementById('sp-meta-desc');
  const ogImageEl = document.getElementById('sp-og-image');
  const canonicalUrlEl = document.getElementById('sp-canonical-url');

  const metaTitleCountEl = document.getElementById('sp-meta-title-count');
  const metaDescCountEl = document.getElementById('sp-meta-desc-count');
  const previewUrlEl = document.getElementById('sp-preview-url');
  const previewTitleEl = document.getElementById('sp-preview-title');
  const previewDescEl = document.getElementById('sp-preview-desc');
  const noindexBadgeEl = document.getElementById('sp-preview-noindex-badge');
  const previewOgImgEl = document.getElementById('sp-preview-og-img');
  const previewOgPlaceholderEl = document.getElementById('sp-preview-og-placeholder');
  const previewSocialDomainEl = document.getElementById('sp-preview-social-domain');
  const previewSocialTitleEl = document.getElementById('sp-preview-social-title');
  const previewSocialDescEl = document.getElementById('sp-preview-social-desc');

  const metaTitleVal = metaTitleEl ? metaTitleEl.value : '';
  const metaDescVal = metaDescEl ? metaDescEl.value : '';
  if (metaTitleCountEl) metaTitleCountEl.textContent = `${metaTitleVal.length} / 60`;
  if (metaDescCountEl) metaDescCountEl.textContent = `${metaDescVal.length} / 160`;

  const fallbackTitle = (titleEl && titleEl.value.trim()) || 'KeepUp — Status & Dashboard';
  const effectiveTitle = (metaTitleVal && metaTitleVal.trim()) || fallbackTitle;

  const fallbackDesc = (descEl && descEl.value.trim()) || 'Real-time system status and service health telemetry powered by KeepUp.';
  const effectiveDesc = (metaDescVal && metaDescVal.trim()) || fallbackDesc;

  const slug = (slugEl && slugEl.value.trim().toLowerCase()) || 'default';
  const host = window.location.host || 'status.example.com';
  const protocol = window.location.protocol || 'https:';
  const defaultUrl = slug === 'default'
    ? `${protocol}//${host}/status`
    : `${protocol}//${host}/status/${encodeURIComponent(slug)}`;
  const canonicalVal = (canonicalUrlEl && canonicalUrlEl.value.trim()) || '';
  const effectiveUrl = canonicalVal || defaultUrl;

  let displayDomain = host;
  try {
    const parsed = new URL(effectiveUrl);
    displayDomain = parsed.hostname;
  } catch (_) {}

  if (previewUrlEl) previewUrlEl.textContent = effectiveUrl;
  if (previewTitleEl) previewTitleEl.textContent = effectiveTitle;
  if (previewDescEl) previewDescEl.textContent = effectiveDesc;

  if (previewSocialDomainEl) previewSocialDomainEl.textContent = displayDomain;
  if (previewSocialTitleEl) previewSocialTitleEl.textContent = effectiveTitle;
  if (previewSocialDescEl) previewSocialDescEl.textContent = effectiveDesc;

  const isIndexingAllowed = allowIndexingEl ? allowIndexingEl.checked : true;
  if (typeof syncStatusPageIndexingVisibility === 'function') {
    syncStatusPageIndexingVisibility(isIndexingAllowed);
  } else {
    const seoDetailsEl = document.getElementById('sp-seo-details');
    if (seoDetailsEl) {
      if (isIndexingAllowed) {
        seoDetailsEl.classList.remove('hidden');
      } else {
        seoDetailsEl.classList.add('hidden');
      }
    }
  }

  if (noindexBadgeEl) {
    if (isIndexingAllowed) {
      noindexBadgeEl.classList.add('hidden');
    } else {
      noindexBadgeEl.classList.remove('hidden');
    }
  }

  const ogImageUrl = ogImageEl ? ogImageEl.value.trim() : '';
  if (previewOgImgEl && previewOgPlaceholderEl) {
    if (ogImageUrl) {
      previewOgImgEl.src = ogImageUrl;
      previewOgImgEl.classList.remove('hidden');
      previewOgPlaceholderEl.classList.add('hidden');
    } else {
      previewOgImgEl.src = '';
      previewOgImgEl.classList.add('hidden');
      previewOgPlaceholderEl.classList.remove('hidden');
    }
  }
}
window.updateStatusPageSeoPreview = updateStatusPageSeoPreview;

function openCreateStatusPageForm() {
  const isEditEl = document.getElementById('sp-is-edit');
  const slugEl = document.getElementById('sp-slug');
  const titleEl = document.getElementById('sp-title');
  const descEl = document.getElementById('sp-desc');
  const isPublicEl = document.getElementById('sp-is-public');
  const allowIndexingEl = document.getElementById('sp-allow-indexing');
  const metaTitleEl = document.getElementById('sp-meta-title');
  const metaDescEl = document.getElementById('sp-meta-desc');
  const ogImageEl = document.getElementById('sp-og-image');
  const canonicalUrlEl = document.getElementById('sp-canonical-url');
  const submitBtn = document.getElementById('sp-submit-btn');

  if (isEditEl) isEditEl.value = 'false';
  if (slugEl) {
    slugEl.value = '';
    slugEl.disabled = false;
  }
  if (titleEl) titleEl.value = '';
  if (descEl) descEl.value = '';
  if (isPublicEl) isPublicEl.checked = true;
  if (allowIndexingEl) allowIndexingEl.checked = true;
  if (typeof syncStatusPageIndexingVisibility === 'function') {
    syncStatusPageIndexingVisibility(true);
  }
  if (metaTitleEl) metaTitleEl.value = '';
  if (metaDescEl) metaDescEl.value = '';
  if (ogImageEl) ogImageEl.value = '';
  if (canonicalUrlEl) canonicalUrlEl.value = '';
  if (submitBtn) submitBtn.innerText = 'Create Status Page';

  populateMonitorsChecklist([]);
  updateStatusPageSeoPreview();
  switchStatusPageTab('form');
}

async function openEditStatusPageForm(slug) {
  const isEditEl = document.getElementById('sp-is-edit');
  const slugEl = document.getElementById('sp-slug');
  const titleEl = document.getElementById('sp-title');
  const descEl = document.getElementById('sp-desc');
  const isPublicEl = document.getElementById('sp-is-public');
  const allowIndexingEl = document.getElementById('sp-allow-indexing');
  const metaTitleEl = document.getElementById('sp-meta-title');
  const metaDescEl = document.getElementById('sp-meta-desc');
  const ogImageEl = document.getElementById('sp-og-image');
  const canonicalUrlEl = document.getElementById('sp-canonical-url');
  const submitBtn = document.getElementById('sp-submit-btn');

  try {
    const res = await (window.apiFetch || fetch)(`/api/admin/status-pages/${encodeURIComponent(slug)}`);
    if (!res.ok) {
      if (window.showToast) window.showToast('Failed to load status page details', 'error');
      return;
    }
    const page = await res.json();

    if (isEditEl) isEditEl.value = 'true';
    if (slugEl) {
      slugEl.value = page.slug;
      slugEl.disabled = true;
    }
    if (titleEl) titleEl.value = page.title;
    if (descEl) descEl.value = page.description || '';
    if (isPublicEl) isPublicEl.checked = page.is_public !== false;
    const isIndexing = page.allow_indexing !== false;
    if (allowIndexingEl) allowIndexingEl.checked = isIndexing;
    if (typeof syncStatusPageIndexingVisibility === 'function') {
      syncStatusPageIndexingVisibility(isIndexing);
    }
    if (metaTitleEl) metaTitleEl.value = page.meta_title || '';
    if (metaDescEl) metaDescEl.value = page.meta_description || '';
    if (ogImageEl) ogImageEl.value = page.og_image_url || '';
    if (canonicalUrlEl) canonicalUrlEl.value = page.canonical_url || '';
    if (submitBtn) submitBtn.innerText = 'Save Changes';

    populateMonitorsChecklist(page.monitors || []);
    updateStatusPageSeoPreview();
    switchStatusPageTab('form');
  } catch (err) {
    if (window.showToast) window.showToast('Network error loading status page', 'error');
  }
}

function populateMonitorsChecklist(assignments = []) {
  const container = document.getElementById('sp-monitors-checklist');
  if (!container) return;

  const monitors = window.allMonitors || [];
  if (monitors.length === 0) {
    container.innerHTML = `
      <div class="text-center py-4 text-white/40 text-xs">
        No monitors configured in the system. Create monitors first before assigning.
      </div>
    `;
    return;
  }

  const assignmentMap = new Map();
  assignments.forEach((a) => {
    assignmentMap.set(a.monitor_id, a);
  });

  container.innerHTML = monitors
    .map((m) => {
      const assigned = assignmentMap.get(m.id);
      const isChecked = !!assigned;
      const groupName = assigned ? assigned.group_name : 'Services';
      const displayOrder = assigned ? assigned.display_order : 0;

      return `
        <div class="flex items-center justify-between gap-3 p-2 rounded-xl bg-white/5 border border-white/5 hover:border-white/10 transition text-xs">
          <div class="flex items-center gap-2.5 min-w-0 flex-1">
            <input type="checkbox" id="sp-m-${m.id}" data-monitor-id="${m.id}" ${isChecked ? 'checked' : ''} class="sp-m-check rounded border-white/20 bg-black/40 text-[#0a84ff] focus:ring-0 cursor-pointer">
            <label for="sp-m-${m.id}" class="truncate cursor-pointer flex-1">
              <div class="font-medium text-white truncate">${escapeHtml(m.name)}</div>
              <div class="text-[10px] text-white/40 font-mono truncate">${escapeHtml(m.url)}</div>
            </label>
          </div>
          <div class="flex items-center gap-2 shrink-0">
            <input type="text" id="sp-grp-${m.id}" value="${escapeHtml(groupName)}" placeholder="Group Name" title="Monitor Group" class="w-32 px-2.5 py-1 rounded-lg bg-black/50 border border-white/10 text-white text-[11px] focus:outline-none focus:ring-1 focus:ring-[#0a84ff]">
            <input type="number" id="sp-ord-${m.id}" value="${displayOrder}" placeholder="0" title="Display Order" class="w-12 px-1 py-1 rounded-lg bg-black/50 border border-white/10 text-white text-[11px] font-mono text-center focus:outline-none focus:ring-1 focus:ring-[#0a84ff]">
          </div>
        </div>
      `;
    })
    .join('');
}

async function handleStatusPageSubmit(event) {
  event.preventDefault();

  const isEdit = document.getElementById('sp-is-edit').value === 'true';
  const slug = document.getElementById('sp-slug').value.trim().toLowerCase();
  const title = document.getElementById('sp-title').value.trim();
  const description = document.getElementById('sp-desc').value.trim() || null;
  const isPublic = document.getElementById('sp-is-public').checked;
  const allowIndexing = document.getElementById('sp-allow-indexing')
    ? document.getElementById('sp-allow-indexing').checked
    : true;
  const metaTitle = document.getElementById('sp-meta-title')
    ? (document.getElementById('sp-meta-title').value.trim() || null)
    : null;
  const metaDescription = document.getElementById('sp-meta-desc')
    ? (document.getElementById('sp-meta-desc').value.trim() || null)
    : null;
  const ogImageUrl = document.getElementById('sp-og-image')
    ? (document.getElementById('sp-og-image').value.trim() || null)
    : null;
  const canonicalUrl = document.getElementById('sp-canonical-url')
    ? (document.getElementById('sp-canonical-url').value.trim() || null)
    : null;

  if (!slug) {
    if (window.showToast) window.showToast('Please enter a valid page slug', 'warning');
    return;
  }
  if (!title) {
    if (window.showToast) window.showToast('Please enter a title', 'warning');
    return;
  }

  // Gather assigned monitors
  const monitorChecks = document.querySelectorAll('.sp-m-check');
  const monitors = [];
  monitorChecks.forEach((chk) => {
    if (chk.checked) {
      const monitorId = chk.getAttribute('data-monitor-id');
      const grpInput = document.getElementById(`sp-grp-${monitorId}`);
      const ordInput = document.getElementById(`sp-ord-${monitorId}`);
      monitors.push({
        monitor_id: monitorId,
        group_name: grpInput && grpInput.value.trim() ? grpInput.value.trim() : 'Services',
        display_order: ordInput && ordInput.value ? parseInt(ordInput.value, 10) : 0,
      });
    }
  });

  const submitBtn = document.getElementById('sp-submit-btn');
  if (submitBtn) {
    submitBtn.disabled = true;
    submitBtn.innerText = 'Saving...';
  }

  try {
    const apiFetch = window.apiFetch || fetch;

    if (isEdit) {
      const res = await apiFetch(`/api/admin/status-pages/${encodeURIComponent(slug)}`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          title,
          description,
          is_public: isPublic,
          monitors,
          allow_indexing: allowIndexing,
          meta_title: metaTitle,
          meta_description: metaDescription,
          og_image_url: ogImageUrl,
          canonical_url: canonicalUrl,
        }),
      });

      if (!res.ok) {
        const err = await res.json().catch(() => ({}));
        throw new Error(err.error || 'Failed to update status page');
      }
    } else {
      // 1. Create status page
      const createRes = await apiFetch('/api/admin/status-pages', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          slug,
          title,
          description,
          is_public: isPublic,
          monitors,
          allow_indexing: allowIndexing,
          meta_title: metaTitle,
          meta_description: metaDescription,
          og_image_url: ogImageUrl,
          canonical_url: canonicalUrl,
        }),
      });

      if (!createRes.ok) {
        const err = await createRes.json().catch(() => ({}));
        throw new Error(err.error || 'Failed to create status page');
      }
    }

    if (window.showToast) {
      window.showToast(`Status page "${slug}" saved successfully`, 'success');
    }

    await fetchStatusPagesList();
    switchStatusPageTab('list');
  } catch (err) {
    if (window.showToast) {
      window.showToast(err.message || 'Error saving status page', 'error');
    }
  } finally {
    if (submitBtn) {
      submitBtn.disabled = false;
      submitBtn.innerText = isEdit ? 'Save Changes' : 'Create Status Page';
    }
  }
}

async function deleteStatusPageConfirm(slug) {
  if (slug === 'default') {
    if (window.showToast) window.showToast('Cannot delete default status page', 'error');
    return;
  }

  if (!confirm(`Are you sure you want to delete status page "${slug}"?`)) {
    return;
  }

  try {
    const apiFetch = window.apiFetch || fetch;
    const res = await apiFetch(`/api/admin/status-pages/${encodeURIComponent(slug)}`, {
      method: 'DELETE',
    });

    if (!res.ok) {
      const err = await res.json().catch(() => ({}));
      throw new Error(err.error || 'Failed to delete status page');
    }

    if (window.showToast) {
      window.showToast(`Status page "${slug}" deleted`, 'info');
    }
    await fetchStatusPagesList();
  } catch (err) {
    if (window.showToast) {
      window.showToast(err.message || 'Error deleting status page', 'error');
    }
  }
}

// ── Planned Maintenance Windows Controller ────────────────────────────────────

let cachedMaintenanceWindows = [];

async function openMaintenanceModal() {
  const backdrop = document.getElementById('maintenance-modal-backdrop');
  const card = document.getElementById('maintenance-modal-card');
  if (!backdrop || !card) return;

  switchMaintenanceTab('list');
  backdrop.classList.remove('hidden');
  requestAnimationFrame(() => {
    card.classList.remove('scale-95', 'opacity-0');
    card.classList.add('scale-100', 'opacity-100');
  });

  await fetchMaintenanceList();
}

function closeMaintenanceModal() {
  const backdrop = document.getElementById('maintenance-modal-backdrop');
  const card = document.getElementById('maintenance-modal-card');
  if (!backdrop || !card) return;

  card.classList.remove('scale-100', 'opacity-100');
  card.classList.add('scale-95', 'opacity-0');
  setTimeout(() => {
    backdrop.classList.add('hidden');
  }, 200);
}

function switchMaintenanceTab(tab) {
  const tabList = document.getElementById('maint-tab-list');
  const tabForm = document.getElementById('maint-tab-form');
  const viewList = document.getElementById('maint-view-list');
  const viewForm = document.getElementById('maint-edit-form');

  if (!tabList || !tabForm || !viewList || !viewForm) return;

  if (tab === 'list') {
    tabList.className = 'flex-1 py-1.5 px-3 rounded-xl transition-all duration-200 bg-white/10 text-white font-semibold shadow-sm';
    tabForm.className = 'flex-1 py-1.5 px-3 rounded-xl transition-all duration-200 text-white/50 hover:text-white';
    viewList.classList.remove('hidden');
    viewForm.classList.add('hidden');
  } else {
    tabForm.className = 'flex-1 py-1.5 px-3 rounded-xl transition-all duration-200 bg-white/10 text-white font-semibold shadow-sm';
    tabList.className = 'flex-1 py-1.5 px-3 rounded-xl transition-all duration-200 text-white/50 hover:text-white';
    viewForm.classList.remove('hidden');
    viewList.classList.add('hidden');
  }
}

async function fetchMaintenanceList() {
  const container = document.getElementById('maint-windows-table-container');
  if (!container) return;

  try {
    const apiFetch = window.apiFetch || fetch;
    const res = await apiFetch('/api/admin/maintenance');
    if (!res.ok) {
      const err = await res.json().catch(() => ({}));
      container.innerHTML = `<div class="p-6 text-center text-[#ff453a] text-xs">${escapeHtml(err.error || 'Failed to load maintenance windows')}</div>`;
      return;
    }

    cachedMaintenanceWindows = await res.json();
    renderMaintenanceList(cachedMaintenanceWindows);
  } catch (err) {
    container.innerHTML = `<div class="p-6 text-center text-[#ff453a] text-xs">Network error loading maintenance windows</div>`;
  }
}

function toLocalDatetimeInput(isoStr) {
  if (!isoStr) return '';
  const d = new Date(isoStr);
  const pad = (n) => String(n).padStart(2, '0');
  const year = d.getFullYear();
  const month = pad(d.getMonth() + 1);
  const day = pad(d.getDate());
  const hours = pad(d.getHours());
  const minutes = pad(d.getMinutes());
  return `${year}-${month}-${day}T${hours}:${minutes}`;
}

function renderMaintenanceList(windows) {
  const container = document.getElementById('maint-windows-table-container');
  if (!container) return;

  if (!windows || windows.length === 0) {
    container.innerHTML = `
      <div class="p-8 text-center text-white/40 text-xs glass-card rounded-2xl">
        No scheduled maintenance windows found.
      </div>
    `;
    return;
  }

  const now = new Date();

  container.innerHTML = windows
    .map((w) => {
      const start = new Date(w.start_time);
      const end = new Date(w.end_time);
      const isActive = w.is_active || (now >= start && now <= end);
      const isPast = now > end;

      let badgeHtml = '';
      if (isActive) {
        badgeHtml = '<span class="text-[9px] font-mono uppercase bg-purple-500/20 text-[#c084fc] px-2 py-0.5 rounded-full border border-purple-500/30 font-semibold">Active</span>';
      } else if (isPast) {
        badgeHtml = '<span class="text-[9px] font-mono uppercase bg-white/10 text-white/40 px-2 py-0.5 rounded-full border border-white/5">Completed</span>';
      } else {
        badgeHtml = '<span class="text-[9px] font-mono uppercase bg-amber-500/20 text-[#ffd60a] px-2 py-0.5 rounded-full border border-amber-500/30">Upcoming</span>';
      }

      const monitorCount = (w.monitor_ids || []).length;
      const monitorLabel = monitorCount === 0 ? 'All Monitors' : `${monitorCount} monitor${monitorCount === 1 ? '' : 's'}`;

      return `
        <div class="flex items-center justify-between p-3.5 rounded-2xl bg-white/5 border border-white/5 hover:border-white/10 transition">
          <div class="min-w-0 flex-1 pr-3">
            <div class="flex items-center gap-2">
              <span class="font-semibold text-white text-sm truncate">${escapeHtml(w.title)}</span>
              ${badgeHtml}
            </div>
            ${w.description ? `<p class="text-xs text-white/50 truncate mt-0.5">${escapeHtml(w.description)}</p>` : ''}
            <div class="flex items-center gap-2 text-[10px] text-white/40 font-mono mt-1">
              <span>${start.toLocaleString()} → ${end.toLocaleString()}</span>
              <span>•</span>
              <span class="text-white/60">${monitorLabel}</span>
            </div>
          </div>
          <div class="flex items-center gap-1.5 shrink-0">
            <button type="button" data-modal-action="edit-maintenance" data-id="${escapeHtml(w.id)}" class="p-1.5 rounded-lg bg-white/5 hover:bg-white/10 text-white/70 hover:text-white transition" title="Edit Maintenance Window">
              <svg class="w-3.5 h-3.5 pointer-events-none" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M11 5H6a2 2 0 00-2 2v11a2 2 0 002 2h11a2 2 0 002-2v-5m-1.414-9.414a2 2 0 112.828 2.828L11.828 15H9v-2.828l8.586-8.586z"/></svg>
            </button>
            <button type="button" data-modal-action="delete-maintenance" data-id="${escapeHtml(w.id)}" class="p-1.5 rounded-lg bg-white/5 hover:bg-[#ff453a]/20 text-white/70 hover:text-[#ff453a] transition" title="Delete Maintenance Window">
              <svg class="w-3.5 h-3.5 pointer-events-none" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M19 7l-.867 12.142A2 2 0 0116.138 21H7.862a2 2 0 01-1.995-1.858L5 7m5 4v6m4-6v6m1-10V4a1 1 0 00-1-1h-4a1 1 0 00-1 1v3M4 7h16"/></svg>
            </button>
          </div>
        </div>
      `;
    })
    .join('');
}

function openCreateMaintenanceForm() {
  const isEditEl = document.getElementById('maint-is-edit');
  const editIdEl = document.getElementById('maint-edit-id');
  const titleEl = document.getElementById('maint-title');
  const descEl = document.getElementById('maint-desc');
  const startEl = document.getElementById('maint-start-time');
  const endEl = document.getElementById('maint-end-time');
  const submitBtn = document.getElementById('maint-submit-btn');

  if (isEditEl) isEditEl.value = 'false';
  if (editIdEl) editIdEl.value = '';
  if (titleEl) titleEl.value = '';
  if (descEl) descEl.value = '';

  const now = new Date();
  const nextHour = new Date(now.getTime() + 60 * 60 * 1000);
  const twoHours = new Date(now.getTime() + 2 * 60 * 60 * 1000);
  if (startEl) startEl.value = toLocalDatetimeInput(nextHour);
  if (endEl) endEl.value = toLocalDatetimeInput(twoHours);
  if (submitBtn) submitBtn.innerText = 'Schedule Maintenance';

  populateMaintenanceMonitorsChecklist([]);
  switchMaintenanceTab('form');
}

function openEditMaintenanceForm(id) {
  const w = cachedMaintenanceWindows.find((item) => item.id === id);
  if (!w) return;

  const isEditEl = document.getElementById('maint-is-edit');
  const editIdEl = document.getElementById('maint-edit-id');
  const titleEl = document.getElementById('maint-title');
  const descEl = document.getElementById('maint-desc');
  const startEl = document.getElementById('maint-start-time');
  const endEl = document.getElementById('maint-end-time');
  const submitBtn = document.getElementById('maint-submit-btn');

  if (isEditEl) isEditEl.value = 'true';
  if (editIdEl) editIdEl.value = id;
  if (titleEl) titleEl.value = w.title;
  if (descEl) descEl.value = w.description || '';
  if (startEl) startEl.value = toLocalDatetimeInput(w.start_time);
  if (endEl) endEl.value = toLocalDatetimeInput(w.end_time);
  if (submitBtn) submitBtn.innerText = 'Save Changes';

  populateMaintenanceMonitorsChecklist(w.monitor_ids || []);
  switchMaintenanceTab('form');
}

function populateMaintenanceMonitorsChecklist(selectedIds = []) {
  const container = document.getElementById('maint-monitors-checklist');
  if (!container) return;

  const monitors = window.allMonitors || [];
  if (monitors.length === 0) {
    container.innerHTML = `
      <div class="text-center py-4 text-white/40 text-xs">
        No monitors configured. All monitors will be covered by default.
      </div>
    `;
    return;
  }

  const selectedSet = new Set(selectedIds);

  container.innerHTML = monitors
    .map((m) => {
      const isChecked = selectedSet.has(m.id);
      return `
        <div class="flex items-center justify-between gap-3 p-2 rounded-xl bg-white/5 border border-white/5 hover:border-white/10 transition text-xs">
          <div class="flex items-center gap-2.5 min-w-0 flex-1">
            <input type="checkbox" id="maint-m-${m.id}" data-monitor-id="${m.id}" ${isChecked ? 'checked' : ''} class="maint-m-check rounded border-white/20 bg-black/40 text-[#c084fc] focus:ring-0 cursor-pointer">
            <label for="maint-m-${m.id}" class="truncate cursor-pointer flex-1">
              <div class="font-medium text-white truncate">${escapeHtml(m.name)}</div>
              <div class="text-[10px] text-white/40 font-mono truncate">${escapeHtml(m.url)}</div>
            </label>
          </div>
        </div>
      `;
    })
    .join('');
}

function toggleAllMaintenanceMonitors() {
  const checks = document.querySelectorAll('.maint-m-check');
  const btn = document.getElementById('maint-toggle-all-btn');
  if (checks.length === 0) return;

  const anyUnchecked = Array.from(checks).some((c) => !c.checked);
  checks.forEach((c) => (c.checked = anyUnchecked));
  if (btn) {
    btn.innerText = anyUnchecked ? 'Deselect All' : 'Select All';
  }
}

async function handleMaintenanceSubmit(event) {
  event.preventDefault();

  const isEdit = document.getElementById('maint-is-edit').value === 'true';
  const id = document.getElementById('maint-edit-id').value;
  const title = document.getElementById('maint-title').value.trim();
  const description = document.getElementById('maint-desc').value.trim() || null;
  const startTimeInput = document.getElementById('maint-start-time').value;
  const endTimeInput = document.getElementById('maint-end-time').value;

  if (!title) {
    if (window.showToast) window.showToast('Please enter a maintenance title', 'warning');
    return;
  }
  if (!startTimeInput || !endTimeInput) {
    if (window.showToast) window.showToast('Please select start and end times', 'warning');
    return;
  }

  const startDt = new Date(startTimeInput);
  const endDt = new Date(endTimeInput);
  if (endDt <= startDt) {
    if (window.showToast) window.showToast('End time must be after start time', 'warning');
    return;
  }

  const monitorChecks = document.querySelectorAll('.maint-m-check');
  const monitor_ids = [];
  monitorChecks.forEach((chk) => {
    if (chk.checked) {
      monitor_ids.push(chk.getAttribute('data-monitor-id'));
    }
  });

  const submitBtn = document.getElementById('maint-submit-btn');
  if (submitBtn) {
    submitBtn.disabled = true;
    submitBtn.innerText = 'Saving...';
  }

  try {
    const apiFetch = window.apiFetch || fetch;
    const payload = {
      title,
      description,
      start_time: startDt.toISOString(),
      end_time: endDt.toISOString(),
      monitor_ids,
    };

    let res;
    if (isEdit) {
      res = await apiFetch(`/api/admin/maintenance/${encodeURIComponent(id)}`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      });
    } else {
      res = await apiFetch('/api/admin/maintenance', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      });
    }

    if (!res.ok) {
      const err = await res.json().catch(() => ({}));
      throw new Error(err.error || 'Failed to save maintenance window');
    }

    if (window.showToast) {
      window.showToast(isEdit ? 'Maintenance window updated' : 'Maintenance window scheduled', 'success');
    }

    switchMaintenanceTab('list');
    await fetchMaintenanceList();
  } catch (err) {
    if (window.showToast) {
      window.showToast(err.message || 'Error saving maintenance window', 'error');
    }
  } finally {
    if (submitBtn) {
      submitBtn.disabled = false;
      submitBtn.innerText = isEdit ? 'Save Changes' : 'Schedule Maintenance';
    }
  }
}

async function deleteMaintenanceConfirm(id, title) {
  if (!confirm(`Are you sure you want to cancel and delete maintenance window "${title}"?`)) {
    return;
  }

  try {
    const apiFetch = window.apiFetch || fetch;
    const res = await apiFetch(`/api/admin/maintenance/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    });

    if (!res.ok) {
      const err = await res.json().catch(() => ({}));
      throw new Error(err.error || 'Failed to delete maintenance window');
    }

    if (window.showToast) {
      window.showToast(`Maintenance window "${title}" deleted`, 'info');
    }
    await fetchMaintenanceList();
  } catch (err) {
    if (window.showToast) {
      window.showToast(err.message || 'Error deleting maintenance window', 'error');
    }
  }
}

// Global exports
window.openStatusPagesModal = openStatusPagesModal;
window.closeStatusPagesModal = closeStatusPagesModal;
window.switchStatusPageTab = switchStatusPageTab;
window.openCreateStatusPageForm = openCreateStatusPageForm;
window.openEditStatusPageForm = openEditStatusPageForm;
window.handleStatusPageSubmit = handleStatusPageSubmit;
window.deleteStatusPageConfirm = deleteStatusPageConfirm;

window.openMaintenanceModal = openMaintenanceModal;
window.closeMaintenanceModal = closeMaintenanceModal;
window.switchMaintenanceTab = switchMaintenanceTab;
window.fetchMaintenanceList = fetchMaintenanceList;
window.openCreateMaintenanceForm = openCreateMaintenanceForm;
window.openEditMaintenanceForm = openEditMaintenanceForm;
window.handleMaintenanceSubmit = handleMaintenanceSubmit;
window.deleteMaintenanceConfirm = deleteMaintenanceConfirm;
window.toggleAllMaintenanceMonitors = toggleAllMaintenanceMonitors;

window.toggleTemplateMode = toggleTemplateMode;
window.updateTemplatePreview = updateTemplatePreview;
window.handleMonitorSubmit = handleMonitorSubmit;
window.submitMonitorForm = handleMonitorSubmit;
window.submitWebhookForm = submitWebhookForm;
window.handleWebhookSubmit = submitWebhookForm;
window.testWebhook = testWebhook;
window.triggerTestNotification = testWebhook;
window.openEditWebhookModal = openEditWebhookModal;
window.openEditMonitorModal = openEditMonitorModal;
window.switchModalTab = switchModalTab;
window.closeModal = closeModal;
window.resetWebhookForm = resetWebhookForm;
window.deleteWebhook = deleteWebhook;

document.addEventListener('click', (e) => {
  const btn = e.target.closest('[data-modal-action]');
  if (!btn) return;
  const action = btn.dataset.modalAction;
  const id = btn.dataset.id;
  if (!id) return;

  if (action === 'edit-webhook') {
    const wh = (cachedWebhooks || []).find((x) => x.id === id);
    if (wh) populateWebhookForm(wh);
  } else if (action === 'delete-webhook') {
    const wh = (cachedWebhooks || []).find((x) => x.id === id);
    deleteWebhook(id, wh ? wh.name : '');
  } else if (action === 'edit-maintenance') {
    openEditMaintenanceForm(id);
  } else if (action === 'delete-maintenance') {
    const mw = (cachedMaintenanceWindows || []).find((x) => x.id === id);
    deleteMaintenanceConfirm(id, mw ? mw.title : '');
  } else if (action === 'edit-status-page') {
    openEditStatusPageForm(id);
  } else if (action === 'delete-status-page') {
    deleteStatusPageConfirm(id);
  }
});

document.addEventListener('DOMContentLoaded', () => {
  const providerSelect = document.getElementById('w-provider');
  if (providerSelect) {
    providerSelect.addEventListener('change', updateTemplatePreview);
  }

  const { backdrop } = getModalElements();
  if (backdrop) {
    backdrop.addEventListener('click', (e) => {
      if (e.target === backdrop) {
        closeModal();
      }
    });
  }

  const spBackdrop = document.getElementById('status-pages-modal-backdrop');
  if (spBackdrop) {
    spBackdrop.addEventListener('click', (e) => {
      if (e.target === spBackdrop) {
        closeStatusPagesModal();
      }
    });
  }

  const maintBackdrop = document.getElementById('maintenance-modal-backdrop');
  if (maintBackdrop) {
    maintBackdrop.addEventListener('click', (e) => {
      if (e.target === maintBackdrop) {
        closeMaintenanceModal();
      }
    });
  }

  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      const { backdrop: modalEl } = getModalElements();
      if (modalEl && !modalEl.classList.contains('hidden')) {
        closeModal();
      }
      const logsModal = document.getElementById('logs-modal');
      if (logsModal && !logsModal.classList.contains('hidden')) {
        closeLogsModal();
      }
      const spModal = document.getElementById('status-pages-modal-backdrop');
      if (spModal && !spModal.classList.contains('hidden')) {
        closeStatusPagesModal();
      }
      const maintModal = document.getElementById('maintenance-modal-backdrop');
      if (maintModal && !maintModal.classList.contains('hidden')) {
        closeMaintenanceModal();
      }
      const badgeModal = document.getElementById('badge-modal');
      if (badgeModal && !badgeModal.classList.contains('hidden') && typeof closeBadgeModal === 'function') {
        closeBadgeModal();
      }
      const singleDelModal = document.getElementById('single-delete-modal');
      if (singleDelModal && !singleDelModal.classList.contains('hidden') && typeof closeSingleDeleteModal === 'function') {
        closeSingleDeleteModal();
      }
    }
  });
});
