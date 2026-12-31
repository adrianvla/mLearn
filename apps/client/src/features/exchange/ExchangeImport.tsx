import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ExchangeGroup, ExchangePreview, ExchangeTally } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Select } from '@mlearn/ui/select';
import { Row, SettingRow } from '@mlearn/ui/layout';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import type { ExchangeHost } from '../../bootstrap/RuntimeProvider';
import type { Failure } from '../failure';
import { AnkiNoteTypes } from './AnkiNoteTypes';
import { IssueList } from './IssueList';
import { defaultPackage, exchangeFailure, formatLabel, groupLabel, items, tallyText, type PackageOption } from './copy';

type GroupState = { chosen: string | null; processed: number; total: number; tally: ExchangeTally | null; running: boolean; error: Failure | null };
const key = (group: ExchangeGroup) => `${group.language ?? ''}\u0000${group.packageId ?? ''}`;

export function ExchangeImport({ client, host, packages: loaded, onImported }: {
  readonly client: RuntimeClient; readonly host: ExchangeHost;
  /** The installed languages. Missing while they are loading. */
  readonly packages: readonly PackageOption[] | null;
  readonly onImported?: () => void;
}) {
  const packages = loaded ?? [];
  const [preview, setPreview] = useState<ExchangePreview | null>(null);
  const [groups, setGroups] = useState<Record<string, GroupState>>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const picked = useRef<{ source: string | null; release: () => Promise<void> } | null>(null);
  const alive = useRef(true);

  async function release() {
    const current = picked.current;
    picked.current = null;
    if (!current) return;
    if (current.source) await client.releaseExchange(current.source).catch(() => undefined);
    await current.release();
  }
  useEffect(() => { alive.current = true; return () => { alive.current = false; void release(); }; }, [client]);

  async function choose() {
    if (busy) return;
    setBusy(true); setError(null);
    try {
      const chosen = await host.pickSource();
      if (!chosen) return;
      await release();
      picked.current = { source: null, release: chosen.release };
      const value = await client.inspectExchange(chosen.path);
      picked.current.source = value.source;
      if (!alive.current) return;
      setPreview(value);
      setGroups(Object.fromEntries(value.groups.map(group => [key(group), {
        chosen: null, processed: 0, total: group.items, tally: null, running: false, error: null,
      }])));
    } catch (cause) {
      if (alive.current) { setPreview(null); setError(exchangeFailure(cause, 'This file couldn’t be checked.')); }
    } finally { if (alive.current) setBusy(false); }
  }

  function update(group: ExchangeGroup, change: (state: GroupState) => GroupState) {
    setGroups(previous => ({ ...previous, [key(group)]: change(previous[key(group)]!) }));
  }

  async function importGroup(group: ExchangeGroup) {
    const state = groups[key(group)];
    const packageId = state?.chosen ?? defaultPackage(group, packages);
    if (!preview || !state || !packageId || busy) return;
    setBusy(true);
    update(group, value => ({ ...value, running: true, error: null }));
    let offset: number | null = state.tally && state.processed < state.total ? state.processed : 0;
    let total: ExchangeTally = state.processed < state.total && state.tally ? state.tally : {
      created: 0, reused: 0, updated: 0, reviews: 0, issues: [],
    };
    try {
      while (offset !== null) {
        const progress = await client.importExchange(preview.source, group.language, packageId, offset);
        total = { created: total.created + progress.tally.created, reused: total.reused + progress.tally.reused,
          updated: total.updated + progress.tally.updated, reviews: total.reviews + progress.tally.reviews,
          issues: [...total.issues, ...progress.tally.issues].slice(0, 200) };
        offset = progress.next;
        if (!alive.current) return;
        const snapshot = total;
        update(group, value => ({ ...value, processed: progress.processed, total: progress.total, tally: snapshot }));
      }
    } catch (cause) {
      if (alive.current) update(group, value => ({ ...value, error: exchangeFailure(cause, 'The import stopped. Items already imported are kept; retry to continue.') }));
    } finally {
      if (alive.current) { update(group, value => ({ ...value, running: false })); setBusy(false); }
    }
  }

  return <View style={styles.root}>
    <Row>
      <Button label="Choose file to import" icon="plus" variant="secondary" busy={busy && !preview} disabled={busy}
        onPress={() => void choose()} />
    </Row>
    {error ? <FailureNotice message={error.message} detail={error.detail} /> : null}
    {preview ? <View style={styles.preview} testID="exchange-preview">
      <View style={styles.heading}>
        <Text variant="listTitle" accessibilityRole="header">{preview.title || formatLabel[preview.format]}</Text>
        <Text variant="detail" muted>{[formatLabel[preview.format], `${preview.media} media files`,
          preview.reviews ? `${preview.reviews} past reviews` : null].filter(Boolean).join(' · ')}</Text>
      </View>
      {preview.groups.map(group => {
        const state = groups[key(group)];
        if (!state) return null;
        const label = loaded ? groupLabel(group, packages) : 'Items';
        // Languages can arrive after the file was read, so the choice follows from what is there now.
        const packageId = state.chosen ?? defaultPackage(group, packages);
        const done = state.tally !== null && state.processed >= state.total;
        return <SettingRow key={key(group)} label={label} description={<>
          <Text variant="detail" muted>{`${items(group.items)}${group.imported ? `, ${group.imported} items already imported` : ''}`}</Text>
          {state.running ? <Text variant="detail" accessibilityLiveRegion="polite">{`Importing ${state.processed} of ${state.total}…`}</Text> : null}
          {state.tally ? <Text variant="detail" tone={done ? 'success' : undefined} accessibilityLiveRegion="polite">{tallyText(state.tally)}</Text> : null}
          {state.tally ? <IssueList issues={state.tally.issues} /> : null}
          {state.error ? <FailureNotice message={state.error.message} detail={state.error.detail} /> : null}
          {packageId ? null : <Text variant="detail" muted>{!loaded ? 'Loading languages…'
            : group.packageId || !packages.length ? 'Install this language in Settings › Languages to import these items.' : 'Choose a language first.'}</Text>}
        </>}>
          {group.packageId ? null : <Select label={`Language for ${label}`} value={packageId}
            placeholder="Choose language" options={packages} disabled={busy}
            onValueChange={chosen => update(group, value => ({ ...value, chosen }))} />}
          <Button label={state.error ? 'Retry import' : done ? 'Import again' : 'Import'}
            accessibilityLabel={`Import ${label}`} variant={preview.groups.length > 1 ? 'secondary' : 'primary'} busy={state.running} disabled={busy || !packageId}
            onPress={() => void importGroup(group)} />
        </SettingRow>;
      })}
      {preview.format === 'anki' ? <AnkiNoteTypes key={preview.source} client={client} source={preview.source} packages={loaded} isMain onImported={onImported} /> : null}
      <IssueList issues={preview.issues} title="Not imported" />
    </View> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.medium, minWidth: 0 },
  preview: { gap: theme.spacing.small, minWidth: 0 },
  heading: { gap: theme.spacing.tiny / 2, paddingTop: theme.spacing.small },
}));
