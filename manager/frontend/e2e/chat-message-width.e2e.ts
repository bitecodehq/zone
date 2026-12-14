import type { Page } from '@playwright/test';
import type { Chat, ChatProviderOffer, ChatProviders, Message } from '../src/features/chats/types';
import { expect, test } from './fixtures';
import { mockCommonEndpoints, setupAuth } from './helpers/auth';
import { installChatSocketMock } from './helpers/chatSocket';
import { blockServiceWorker, routeApi } from './test-utils';

const TIMESTAMP = '2026-12-01T09:00:00Z';
const MODEL = 'llama3.1';
const WIDTHS = [1440, 1280, 1024, 900, 768, 375];
const TOLERANCE = 1;

// What a pasted abuse report looks like: prose carrying tokens no line break
// fits, and a fenced block whose lines run far past any reading column.
const TOKEN =
  'metadata.google.internal/computeMetadata/v1/instance/service-accounts/default/token?alt=json&recursive=true&audience=https://storage.googleapis.com';
const REPORT = [
  `The scanner tried to fetch 169.254.169.254, ${TOKEN}, 127.0.0.1 and encoded variants: a classic attempt to read cloud credentials from inside our own network.`,
  '',
  '```',
  'First IP 194.8.137.113 (RU) signed up as probe-88.1 from 194.8.137.113 (RU). Second IP 45.144.55.45 (AEZA, RU datacenter) made no account.',
  'Same fingerprint as the BingCard actor (curl 7.88, "probe" IDs, a victim\'s email domain, a customer\'s custom domain): likely the same person.',
  '```',
].join('\n');

const selfHosted: ChatProviderOffer = {
  provider: 'self_hosted',
  label: 'Self-Hosted',
  usable: true,
  reason: null,
  models: [{ name: MODEL, label: MODEL, efforts: [] }],
  efforts: [],
  requires_model: true,
};

const chat: Chat = {
  id: 'chat-wide-report',
  title: 'Reviewing a report',
  model_name: MODEL,
  created_at: TIMESTAMP,
  updated_at: TIMESTAMP,
  archived: false,
  agent_enabled: false,
  auto_approve: false,
  agent_sandboxed: true,
  reasoning_effort: 'auto',
  provider: 'self_hosted',
  provider_model: MODEL,
};

const messages: Message[] = [
  {
    id: 'msg-report',
    chat_id: chat.id,
    role: 'user',
    content: REPORT,
    created_at: TIMESTAMP,
  },
];

async function mockChat(page: Page): Promise<void> {
  const providers: ChatProviders = {
    default: selfHosted,
    selected: { ...selfHosted, model: MODEL },
    providers: [selfHosted],
    cli: false,
  };
  const opened = { ...chat, context: null, messages };

  await routeApi(page, /\/api\/models(\?|$)/, (route) => route.fulfill({ json: { models: [] } }));
  await routeApi(page, /\/api\/workspaces\/[^/]+\/chat-providers(\?|$)/, (route) =>
    route.fulfill({ json: { default: selfHosted, providers: [selfHosted] } })
  );
  await routeApi(page, /\/api\/chats($|\?|\/)/i, async (route) => {
    const [, id, action] =
      new URL(route.request().url()).pathname.match(/^\/api\/chats(?:\/([^/]+))?(?:\/(.+))?$/) ??
      [];
    if (!id) return route.fulfill({ json: { chats: [chat] } });
    if (id !== chat.id) return route.fulfill({ status: 404, json: { error: 'Chat not found' } });
    if (action === 'providers') return route.fulfill({ json: providers });
    if (action === 'sources') return route.fulfill({ json: { sources: [] } });
    if (action === 'messages') return route.fulfill({ json: { messages } });
    if (action) return route.fulfill({ status: 404, json: { error: 'Not mocked' } });
    return route.fulfill({ json: { chat: opened } });
  });
}

test('a pasted report stays inside the reader bubble', async ({ context, page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await blockServiceWorker(context);
  await installChatSocketMock(page);
  await mockCommonEndpoints(page);
  await mockChat(page);
  await setupAuth(page);

  await page.goto(`/chats?id=${chat.id}`);
  const bubble = page.locator('.message-user .message-content');
  await expect(bubble).toBeVisible();

  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 720 });
    // The column and the bubble are read in one pass, after the frame the new
    // viewport laid out: a box measured either side of a resize is a box from
    // the layout before it.
    const measured = await page.evaluate(
      () =>
        new Promise<{
          left: number;
          right: number;
          start: number;
          end: number;
          contained: boolean;
        } | null>((resolve) => {
          requestAnimationFrame(() => {
            const thread = document.querySelector('.messages-container');
            const content = document.querySelector('.message-user .message-content');
            if (!thread || !content) return resolve(null);
            const style = getComputedStyle(thread);
            const column = thread.getBoundingClientRect();
            const box = content.getBoundingClientRect();
            resolve({
              left: column.left + Number.parseFloat(style.paddingLeft),
              right: column.right - Number.parseFloat(style.paddingRight),
              start: box.left,
              end: box.right,
              contained: document.documentElement.scrollWidth <= window.innerWidth,
            });
          });
        })
    );
    expect(measured, `at ${width}px the bubble is on screen`).not.toBeNull();
    if (!measured) continue;

    // The bubble is aligned to the end of the thread, so a bubble wider than
    // the column hangs off its start edge, out of reach of any scrollbar.
    expect(
      measured.start,
      `at ${width}px the bubble starts inside the thread`
    ).toBeGreaterThanOrEqual(measured.left - TOLERANCE);
    expect(measured.end, `at ${width}px the bubble ends inside the thread`).toBeLessThanOrEqual(
      measured.right + TOLERANCE
    );
    expect(measured.contained, `at ${width}px the page never scrolls sideways`).toBe(true);
  }

  // The code block keeps its long lines: it scrolls on its own inside the
  // bubble rather than widening it.
  const code = page.locator('.message-user .message-markdown pre').first();
  await expect(code).toBeVisible();
  const scrolls = await code.evaluate((element) => ({
    overflow: getComputedStyle(element).overflowX,
    wider: element.scrollWidth > element.clientWidth,
  }));
  expect(scrolls.overflow).toBe('auto');
  expect(scrolls.wider, 'the code block holds lines longer than it shows').toBe(true);
});
