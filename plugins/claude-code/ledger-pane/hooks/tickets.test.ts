import { describe, expect, test } from 'claude-code/testing'

import type { TicketItem } from '../types'
import { TICKET_SCHEMA, ticketDetail, ticketRequest } from './tickets.ts'

// December 21 where the test runs: the pane prints the reader's local day,
// so a time fixed in UTC would be another day in some time zones.
const AT = new Date(2026, 11, 21, 12).toISOString()

/** An open Jira ticket with every field filled in; tests override what they vary. */
const ticket = (overrides: Partial<TicketItem> = {}): TicketItem => ({
  project: '/work/here',
  tracker: 'jira',
  id: 'PROJ-41',
  ledgerSession: 'S-0001',
  kind: 'ticket',
  title: 'Fix login',
  status: 'In Progress',
  url: 'https://jira.test/PROJ-41',
  source: 'tool',
  sessionId: 's1',
  createdAt: AT,
  updatedAt: AT,
  settledAt: null,
  reportedAt: AT,
  checkedAt: null,
  ...overrides,
})

describe('checking a ticket', () => {
  // The tracker is part of the ticket's identity, so `Jira` and `jira` must
  // be one; a title is drawn on one row, so it must be one line.
  test('a well-formed call becomes a request', () => {
    expect(ticketRequest({ tracker: 'Jira', id: 'PROJ-41', title: 'Fix\nlogin' })).toEqual({
      tracker: 'jira',
      id: 'PROJ-41',
      title: 'Fix login',
      url: null,
      status: null,
      isOpen: null,
    })
    expect(
      ticketRequest({ tracker: 'github', id: 'owner/repo#12', url: 'https://github.test/owner/repo/issues/12', status: ' OPEN ', is_open: false }),
    ).toEqual({
      tracker: 'github',
      id: 'owner/repo#12',
      title: null,
      url: 'https://github.test/owner/repo/issues/12',
      status: 'OPEN',
      isOpen: false,
    })
  })

  // A name that varies in form would split one tracker's tickets in two.
  test('a tracker that is no plain name is refused', () => {
    const refusal = 'tracker must be a name such as github or jira: letters, digits, - and _.'
    expect(ticketRequest({ id: 'X-1' })).toEqual({ refusal })
    expect(ticketRequest({ tracker: 'my jira', id: 'X-1' })).toEqual({ refusal })
    expect(ticketRequest({ tracker: 5, id: 'X-1' })).toEqual({ refusal })
  })

  // An ID and a link may become a command's arguments: one that starts with
  // a hyphen would be read as an option, and a space or control character is
  // never part of either.
  test('an ID that could pass for an option, or is no single word, is refused', () => {
    const refusal = 'id must not start with "-" or contain spaces.'
    for (const id of ['-rf', 'a b', 'a\nb', 'a\u001b[31mb', 'a\u0000b', 'a\u009bb', 'a\u200bb', 'a\u202eb']) {
      expect(ticketRequest({ tracker: 'jira', id })).toEqual({ refusal })
    }
    for (const id of [undefined, '', '  ', 41]) {
      expect(ticketRequest({ tracker: 'jira', id })).toEqual({ refusal: 'id is needed: the ID the ticket has in its tracker, as text.' })
    }
  })

  test('a link that is not a plain https address is refused', () => {
    const refusal = 'url must be an https address.'
    for (const url of ['http://x.test/1', 'x.test/1', 'https://', 'https://x.test/a b', 'https://x.test/\u001b[31m', '-https://x.test', 7]) {
      expect(ticketRequest({ tracker: 'jira', id: 'X-1', url })).toEqual({ refusal })
    }
  })

  // A link must lead where it reads as leading: an invisible character or a
  // name before `@` hides the host, and one that no parser takes must be
  // refused rather than fail the call.
  test('a link that hides its host, or has none, is refused', () => {
    const refusal = 'url must be an https address.'
    for (const url of [
      'https://@/',
      'https://:80',
      'https:///x.test/1',
      'https://github.com@evil.test/',
      'https://@x.test/',
      'https://github.com\\@evil.test/',
      'https://x.test/\u200b1',
      'https://x.test/\u202e1',
      'https://[x/',
      'https://x.test:port/',
      'https://?a@x.test/',
    ]) {
      expect(ticketRequest({ tracker: 'jira', id: 'X-1', url })).toEqual({ refusal })
    }
    for (const url of ['https://x.test', 'https://x.test:8443/a?b=c#d', 'https://x.test/@pat/repo/1', 'https://x.test?u=a@b', 'https://x.test#a@b']) {
      expect(ticketRequest({ tracker: 'jira', id: 'X-1', url })).toMatchObject({ url })
    }
  })

  // Text taken for true would reopen a ticket Claude meant to close.
  test('a standing that is no yes or no is refused', () => {
    expect(ticketRequest({ tracker: 'jira', id: 'X-1', is_open: 'no' })).toEqual({ refusal: 'is_open must be true or false.' })
  })

  // A title copied from a tracker may hold escape codes, which the terminal
  // must never see; the words around them are kept.
  test('titles and statuses lose their control characters', () => {
    expect(ticketRequest({ tracker: 'jira', id: 'X-1', title: '\u001b[31mFix\u0007\t\r\nlogin\u009b', status: 'In\u0000 Review' })).toMatchObject({
      title: '[31mFix login',
      status: 'In Review',
    })
    expect(ticketRequest({ tracker: 'jira', id: 'X-1', title: ' \n', status: '' })).toMatchObject({ title: null, status: null })
    expect(ticketRequest({ tracker: 'jira', id: 'X-1', title: 5 })).toEqual({ refusal: 'title must be text.' })
    expect(ticketRequest({ tracker: 'jira', id: 'X-1', status: true })).toEqual({ refusal: 'status must be text.' })
  })

  // Claude fills in what the schema requires: the rest must be optional, or
  // an update would have to repeat it.
  test('the schema requires the ticket’s name alone', () => {
    expect(TICKET_SCHEMA.required).toEqual(['tracker', 'id'])
  })
})

describe('a ticket’s detail', () => {
  // With no tracker to ask, this is all there is to show: what the ledger
  // holds, and how old the status is.
  test('title, link, then status and its day', () => {
    expect(ticketDetail(ticket())).toBe('Fix login\nhttps://jira.test/PROJ-41\nIn Progress, as of Dec 21')
    expect(ticketDetail(ticket({ url: null, status: '' }))).toBe('Fix login\nOpen, as of Dec 21')
    expect(ticketDetail(ticket({ url: null, status: '', settledAt: AT }))).toBe('Fix login\nClosed, as of Dec 21')
  })
})
