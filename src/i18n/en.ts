import type { Sayings, Texts } from '.';

// English texts are the keys themselves. Only sentences with a number need their two forms.
export const plurals: Partial<Texts> = {
  '{count} words': { one: '{count} word', other: '{count} words' },
  '{count} dictations': { one: '{count} dictation', other: '{count} dictations' },
  '{part} of {count} dictations': { one: '{part} of {count} dictation', other: '{part} of {count} dictations' },
  'on {count} days': { one: 'on {count} day', other: 'on {count} days' },
  '{count} days': { one: '{count} day', other: '{count} days' },
  '{count} days in a row': { one: '{count} day in a row', other: '{count} days in a row' },
  'Longest: {count} days': { one: 'Longest: {count} day', other: 'Longest: {count} days' },
  '{count} words tidied up': { one: '{count} word tidied up', other: '{count} words tidied up' },
  '{count} words saved': { one: '{count} word saved', other: '{count} words saved' },
  '{count} times': { one: '{count} time', other: '{count} times' },
  '{count} minutes': { one: '{count} minute', other: '{count} minutes' },
  '{count} rules': { one: '{count} rule', other: '{count} rules' },
  'This permanently deletes existing dictations older than {count} days, including their audio. Future dictations expire after {count} days.': {
    one: 'This permanently deletes existing dictations older than {count} day, including their audio. Future dictations expire after {count} day.',
    other: 'This permanently deletes existing dictations older than {count} days, including their audio. Future dictations expire after {count} days.',
  },
  'This permanently deletes audio older than {count} days, including recordings waiting for recovery. Saved text stays in History.': {
    one: 'This permanently deletes audio older than {count} day, including recordings waiting for recovery. Saved text stays in History.',
    other: 'This permanently deletes audio older than {count} days, including recordings waiting for recovery. Saved text stays in History.',
  },
};

export const sayings: Sayings = {
  'Writing it down': ['Catching words', 'Sorting the words', 'Turning it to text', 'Noting it all down'],
  'Cleaning up': ['Tidying up', 'Fixing the commas', 'Removing the ums', 'Smoothing it out', 'Polishing words', 'Dusting it off'],
  'Typing it in': ['Dropping it in', 'Here it comes'],
  'Translating': ['Swapping words', 'Finding the words'],
  'Editing': ['Making the change', 'Reworking it'],
  'Transcribing audio': ['Listening closely', 'Writing it down'],
  'Getting ready. Keep talking.': ['Warming up. Keep talking.', 'Waking up. Just talk.', 'One moment. Keep talking.'],
  'Text appears when you stop.': ['Just talk. Text comes after.', 'Your text comes at the end.'],
};
