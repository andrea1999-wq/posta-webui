import { MailWarning, ShieldQuestion } from 'lucide-react';
import type { AttachmentView, MessageDetail, MessageRef, Pec } from '../../../../shared/types';
import { api } from '../../core/api';
import type { ResolvedTheme } from '../../core/hooks';
import { tr } from '../../core/language';
import { certified } from '../../offline/messages';
import { pecLabel, pecTrouble } from '../pec';
import { Attachments, AttachedMessageView } from './AttachmentViewer';

/** What the envelope declares. Never "certified" said by us: the signature isn't verified, and anyone can write those headers. */
export function PecNotice({
  pec,
  open,
  onEnvelope,
}: {
  pec: Pec;
  open: boolean;
  /** Only when the original takes the envelope's place. */ onEnvelope?: () => void;
}) {
  const bad = pecTrouble(pec);
  return (
    <div className={`notice ${bad ? 'warn' : ''}`}>
      {bad ? <MailWarning size={16} /> : <ShieldQuestion size={16} />}
      <span className="grow">
        {pecLabel(pec)} <span className="muted">{tr`La firma del gestore non è verificata.`}</span>
      </span>
      {onEnvelope && (
        <button className="btn" aria-expanded={open} onClick={onEnvelope}>
          {open ? tr`Nascondi la busta` : tr`Mostra la busta`}
        </button>
      )}
    </div>
  );
}

/** The message inside the envelope, with its attachments. */
export function PecMessage({
  msgRef,
  d,
  original,
  theme,
  onMailto,
  permission,
}: {
  msgRef: MessageRef;
  d: MessageDetail;
  original: AttachmentView;
  theme: ResolvedTheme;
  onMailto: (mailto: string) => void;
  permission: (names: string[]) => Promise<boolean>;
}) {
  const url = api.attachmentUrl(msgRef, original);
  return (
    <AttachedMessageView
      className="pec-original"
      url={url}
      load={(images) =>
        images ? api.attachedMessage(url, true) : certified(msgRef, d, () => api.attachedMessage(url, false))
      }
      theme={theme}
      onMailto={onMailto}
      listing={(list) => (
        <Attachments
          permission={permission}
          msgRef={msgRef}
          inside={original}
          list={list}
          subject={d.subject}
          theme={theme}
          onMailto={onMailto}
        />
      )}
    />
  );
}
