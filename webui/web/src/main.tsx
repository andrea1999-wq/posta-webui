import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { seguiTastiera } from './core/ios';
import { preparaLingua } from './core/language';
import { PENDING_MAILTO_KEY, takeMailtoParam } from './writing/mailto';
import { prendiApp } from './sign-in/connectApp';
import { prendiInvito } from './sign-in/invitation';
import { applicaLarghezze } from './appearance/paneWidths';
import { applicaRighe } from './appearance/previewLines';
import { avviaFogli } from './appearance/sheets';
import { fermaZoomPagina } from './appearance/pinch';
import { applicaDimensione } from './appearance/textSize';
import { applicaScala } from './appearance/uiSize';
import { offlineOn } from './offline/settings';
import './styles';

// Apply the system theme before the first render to avoid a flash.
document.documentElement.dataset.theme = window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
applicaDimensione();
applicaScala();
seguiTastiera();
fermaZoomPagina();
applicaRighe();
applicaLarghezze();
avviaFogli();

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
  // With a copy on the device (offline/) things are asked for even without a network: the copy answers.
  defaultOptions: { queries: { refetchOnWindowFocus: true, retry: 1, networkMode: offlineOn() ? 'always' : 'online', refetchOnReconnect: true } },
});

// Texts first, then the interface. If they don't arrive we go on in Italian: better than an empty page.
void preparaLingua()
  .catch(console.error)
  .then(() => Promise.all([import('./App'), import('./core/dialogs')]))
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
