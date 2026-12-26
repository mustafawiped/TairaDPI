import { useEffect, useState } from 'react';
import { RadioList, RadioListItem } from '@astryxdesign/core/RadioList';
import { Slider } from '@astryxdesign/core/Slider';
import { Switch } from '@astryxdesign/core/Switch';
import { useText } from './i18n/Language';
import type { Profile } from './bridge';

// In the order they are listed.
const splitAt: readonly Profile['splitAt'][] = ['record1', 'record2', 'sni'];
const order: readonly Profile['order'][] = ['normal', 'reverse'];
const fakeMode: readonly Profile['fakeMode'][] = [
  'off',
  'wrong_sequence',
  'ttl',
  'wrong_checksum',
  'sequence_and_checksum',
];

function Choices<T extends string>({
  label,
  choices,
  words,
  value,
  disabled,
  onChange,
}: {
  label: string;
  choices: readonly T[];
  words: Record<T, readonly [title: string, description: string]>;
  value: T;
  disabled: boolean;
  onChange: (value: T) => void;
}) {
  return (
    <RadioList
      label={label}
      size="sm"
      value={value}
      isDisabled={disabled}
      onChange={(next) => !disabled && onChange(next as T)}
    >
      {choices.map((choice) => (
        <RadioListItem
          key={choice}
          value={choice}
          label={words[choice][0]}
          description={words[choice][1]}
          align="start"
        />
      ))}
    </RadioList>
  );
}

export function AdvancedSettings({
  profile,
  disabled,
  onChange,
}: {
  profile: Profile | null;
  disabled: boolean;
  onChange: (profile: Profile) => void;
}) {
  const text = useText().advanced;
  const locked = disabled || !profile;
  const change = (part: Partial<Profile>) => {
    if (!locked) onChange({ ...profile, ...part });
  };
  // The slider moves freely; the value is saved once, when it is let go.
  const savedTtl = profile?.fakeTtl ?? 3;
  const [ttl, setTtl] = useState(savedTtl);
  useEffect(() => setTtl(savedTtl), [savedTtl]);
  const ttlLocked = locked || profile.fakeMode !== 'ttl';
  return (
    <>
      <Choices
        label={text.splitAt}
        choices={splitAt}
        words={text.splitAtChoices}
        value={profile?.splitAt ?? 'record2'}
        disabled={locked}
        onChange={(value) => change({ splitAt: value })}
      />
      <Choices
        label={text.order}
        choices={order}
        words={text.orderChoices}
        value={profile?.order ?? 'normal'}
        disabled={locked}
        onChange={(value) => change({ order: value })}
      />
      <Switch
        label={text.reassembly}
        description={text.reassemblyNote}
        labelPosition="start"
        labelSpacing="spread"
        value={profile?.tcpReassembly ?? false}
        isDisabled={locked}
        onChange={(tcpReassembly) => change({ tcpReassembly })}
      />
      <p className="note">{text.reassemblyCost}</p>
      <Choices
        label={text.fakeMode}
        choices={fakeMode}
        words={text.fakeModeChoices}
        value={profile?.fakeMode ?? 'off'}
        disabled={locked}
        onChange={(value) => change({ fakeMode: value })}
      />
      <Slider
        label={text.ttl}
        description={text.ttlNote}
        min={1}
        max={32}
        value={ttl}
        valueDisplay="text"
        formatValue={text.hops}
        isDisabled={ttlLocked}
        onChange={(value: number) => !ttlLocked && setTtl(value)}
        onChangeEnd={(value: number) =>
          !ttlLocked && value !== savedTtl && change({ fakeTtl: value })
        }
      />
      <p className="note">{text.checksumNote}</p>
      <p className="note">{text.fakeNote}</p>
    </>
  );
}
