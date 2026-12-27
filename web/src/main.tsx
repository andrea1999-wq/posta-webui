import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { seguiTastiera } from './ios';
import { preparaLingua } from './language';
import { PENDING_MAILTO_KEY, takeMailtoParam } from './mailto';
import { prendiApp } from './connectApp';
import { prendiInvito } from './invitation';
import { offlineOn } from './offline';
import { fermaZoomPagina } from './pinch';
import { applicaLarghezze } from './paneWidths';
import { applicaDimensione } from './textSize';
import './styles.css';
import { applicaScala } from './uiSize';

// Apply the system theme before the first render to avoid a flash.
document.documentElement.dataset.theme = window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
applicaDimensione();
applicaLarghezze();
applicaScala();
seguiTastiera();
fermaZoomPagina();

// Opened for a mailto: link (?mailto=…): keep the link for this tab, so it survives a sign-in
// round trip, and drop it from the URL so a reload doesn't open the composer again.
const opened = takeMailtoParam(window.location.search);
if (opened) {
  if (opened.mailto) sessionStorage.setItem(PENDING_MAILTO_KEY, opened.mailto);
  window.history.replaceState(window.history.state, '', window.location.pathname + opened.search + window.location.hash);
}

// Opened by the phone app (?app=…): the request stays in this tab until sign-in.
prendiApp();
// Opened from an invitation (#invito=…).
prendiInvito();

const queryClient = new QueryClient({
  // With a copy on the device (offline.ts) lists are asked for even without a network: the copy answers.
  defaultOptions: { queries: { refetchOnWindowFocus: true, retry: 1, networkMode: offlineOn() ? 'always' : 'online', refetchOnReconnect: true } },
});

// Texts first, then the interface. If they don't arrive we go on in Italian: better than an empty page.
void preparaLingua()
  .catch(console.error)
  .then(() => Promise.all([import('./App'), import('./dialogs')]))
  .then(([{ App }, { Domande }]) =>
    createRoot(document.getElementById('root')!).render(
      <StrictMode>
        <QueryClientProvider client={queryClient}>
          <App />
          <Domande />
        </QueryClientProvider>
      </StrictMode>,
    ),
  );
