// «Поддержать ISK»: ненавязчиво — ссылка внизу боковой панели и строка в «Настройках». Без всплывающих окон
// и напоминаний: панель открывается только по клику. Имени персонажа для донатов нет — ничего не показывается.
import { useEffect, useState } from 'react';
import type { EsiCharacter } from '../types';
import { copyText, donateInfo, donateOpenInGame, donateOpenLink, esiCharacters, type DonateInfo } from '../api';
import { rich, t } from '../i18n';
import { IconWallet, IconX } from '../icons';

let cache: Promise<DonateInfo> | null = null;
function useDonate(): DonateInfo | null {
  const [d, setD] = useState<DonateInfo | null>(null);
  useEffect(() => {
    cache ??= donateInfo().catch(() => ({ character_name: null, boosty_url: null, github_sponsors_url: null }));
    cache.then(setD);
  }, []);
  return d;
}

/** Текст ошибки «Открыть в игре». */
function openError(e: unknown): { text: string; raw: string | null } {
  const s = typeof e === 'string' ? e : e instanceof Error ? e.message : String(e);
  const [code, ...rest] = s.split(': ');
  const raw = rest.join(': ') || null;
  if (['not_in_game', 'need_scope', 'not_found', 'network', 'no_name'].includes(code)) return { text: t(`don.err.${code}`), raw };
  return { text: t('don.err.other'), raw: s };
}

export function DonatePanel({ d, onClose }: { d: DonateInfo; onClose: () => void }) {
  const [chars, setChars] = useState<EsiCharacter[]>([]);
  const [who, setWho] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<{ ok: boolean; text: string; raw?: string | null } | null>(null);
  useEffect(() => {
    esiCharacters().then((l) => { const ok = l.filter((c) => !c.error); setChars(ok); setWho(ok[0]?.char_id ?? null); }).catch(() => {});
  }, []);
  const name = d.character_name!;
  const open = async () => {
    if (who == null) return;
    setBusy(true);
    setMsg(null);
    try {
      const logged = await donateOpenInGame(who);
      setMsg({ ok: true, text: logged ? t('don.opened_after_login') : t('don.opened') });
    } catch (e) {
      const x = openError(e);
      setMsg({ ok: false, text: x.text, raw: x.raw });
    } finally { setBusy(false); }
  };
  const copy = async () => { await copyText(name); setMsg({ ok: true, text: t('don.copied') }); };
  return (
    <div className="donate-pop" data-testid="donate-panel">
      <div className="donate-panel" role="dialog" aria-label={t('don.title')}>
        <h4>{t('don.title')}<span className="spacer" /><button className="btn ghost sm icon" onClick={onClose} title={t('common.close')} data-testid="donate-close"><IconX size={13} /></button></h4>
        <span>{rich('don.text', { name })}</span>
        <span className="muted small">{rich('don.anon')}</span>
        {chars.length > 1 && (
          <select className="input select" value={who ?? ''} onChange={(e) => setWho(Number(e.target.value))} data-testid="donate-char" title={t('don.char_title')}>
            {chars.map((c) => <option key={c.char_id} value={c.char_id}>{c.name}</option>)}
          </select>
        )}
        <div className="field-row wrap">
          <button className="btn primary sm" onClick={open} disabled={busy || who == null} title={who == null ? t('don.need_esi') : t('don.open_title')} data-testid="donate-open">
            {busy ? t('don.opening') : t('don.open')}
          </button>
          <button className="btn sm" onClick={copy} data-testid="donate-copy">{t('don.copy')}</button>
        </div>
        {who == null && <span className="muted small">{t('don.need_esi')}</span>}
        {msg && <span className={`hint ${msg.ok ? 'ok' : 'bad'}`} data-testid="donate-msg"><i />{msg.text}{msg.raw && <span className="muted small" data-raw> ({msg.raw})</span>}</span>}
        {(d.boosty_url || d.github_sponsors_url) && (
          <div className="field-row wrap">
            {d.boosty_url && <button className="link-btn inline" onClick={() => donateOpenLink('boosty')} data-testid="donate-boosty">Boosty</button>}
            {d.github_sponsors_url && <button className="link-btn inline" onClick={() => donateOpenLink('github')} data-testid="donate-github">GitHub Sponsors</button>}
          </div>
        )}
      </div>
    </div>
  );
}

/** Маленькая ссылка внизу боковой панели. */
export function DonateLink() {
  const d = useDonate();
  const [open, setOpen] = useState(false);
  if (!d?.character_name) return null;
  return (
    <>
      <button className="donate-link" onClick={() => setOpen(!open)} data-testid="donate-link">{t('don.link')}</button>
      {open && <DonatePanel d={d} onClose={() => setOpen(false)} />}
    </>
  );
}

/** Строка «Поддержать проект» внизу «Настроек». */
export function DonateRow() {
  const d = useDonate();
  const [open, setOpen] = useState(false);
  if (!d?.character_name) return null;
  return (
    <section className="card setting" data-testid="donate-card">
      <div className="set-ico"><IconWallet size={18} /></div>
      <div className="set-body">
        <h3>{t('don.about')}</h3>
        <p>{t('don.about_desc')}</p>
        <div className="field-row"><button className="btn" onClick={() => setOpen(!open)} data-testid="donate-settings">{t('don.link')}</button></div>
      </div>
      {open && <DonatePanel d={d} onClose={() => setOpen(false)} />}
    </section>
  );
}
