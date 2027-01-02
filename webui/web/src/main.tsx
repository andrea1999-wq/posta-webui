import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { followKeyboard } from './core/ios';
import { prepareLanguage } from './core/language';
import { PENDING_MAILTO_KEY, takeMailtoParam } from './writing/mailto';
import { takeApp } from './sign-in/connectApp';
import { takeAssistant } from './sign-in/connectAssistant';
import { takeInvite } from './sign-in/invitation';
import { followOpenedFiles } from './calendar/openedFile';
import { applyWidths } from './appearance/paneWidths';
import { applyLines } from './appearance/previewLines';
import { startSheets } from './appearance/sheets';
import { stopPageZoom } from './appearance/pinch';
import { applySize } from './appearance/textSize';
import { applyScale } from './appearance/uiSize';
import { canKeep } from './offline/settings';
import './styles';

// Apply the system theme before the first render to avoid a flash.
document.documentElement.dataset.theme = window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
applySize();
applyScale();
followKeyboard();
stopPageZoom();
applyLines();
applyWidths();
startSheets();

// Opened for a mailto: link (?mailto=…): keep the link for this tab, so it survives a sign-in
// round trip, and drop it from the URL so a reload doesn't open the composer again.
const opened = takeMailtoParam(window.location.search);
if (opened) {
  if (opened.mailto) sessionStorage.setItem(PENDING_MAILTO_KEY, opened.mailto);
  window.history.replaceState(
    window.history.state,
    '',
    window.location.pathname + opened.search + window.location.hash,
  );
}

// Opened by the phone app (?app=…): the request stays in this tab until sign-in.
takeApp();
// Opened by an assistant asking to be connected (/oauth/authorize): the same.
takeAssistant();
// Opened from an invitation (#invito=…).
takeInvite();
// Opened by the system for an .ics file.
followOpenedFiles();

const queryClient = new QueryClient({
  // With a copy on the device (offline/) things are asked for even without a network: the copy answers.
  defaultOptions: {
    queries: {
      refetchOnWindowFocus: true,
      retry: 1,
      networkMode: canKeep() ? 'always' : 'online',
      refetchOnReconnect: true,
    },
  },
});

// Texts first, then the interface. If they don't arrive we go on in Italian: better than an empty page.
void prepareLanguage()
  .catch(console.error)
  .then(() => Promise.all([import('./App'), import('./core/dialogs')]))
  .then(([{ App }, { Questions }]) =>
    createRoot(document.getElementById('root')!).render(
      <StrictMode>
        <QueryClientProvider client={queryClient}>
          <App />
          <Questions />
        </QueryClientProvider>
      </StrictMode>,
    ),
  );
