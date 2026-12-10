import type { Locator, Page } from '@playwright/test';
import type { Chat, ChatProviderOffer, ChatProviders } from '../src/features/chats/types';
import { expect, test } from './fixtures';
import { mockCommonEndpoints, setupAuth } from './helpers/auth';
import { installChatSocketMock } from './helpers/chatSocket';
import { mockProjects } from './layout-fixtures';
import { blockServiceWorker, routeApi } from './test-utils';

const TIMESTAMP = '2026-11-01T09:00:00Z';
const TITLE = 'Chat with orcarouter/Qwen3.8-27B-Uncensored-Heretic about the indexer';
const MODEL = 'orcarouter/Qwen3.8-27B-Uncensored-Heretic';
const WIDTHS = [1440, 1280, 1180, 1100, 1024, 960, 900, 840, 800, 769, 375];
const TOLERANCE = 0.5;

const selfHosted: ChatProviderOffer = {
  provider: 'self_hosted',
  label: 'Self-Hosted',
  usable: true,
  reason: null,
  models: [
    {
      name: MODEL,
      label: 'Qwen3.8-27B-Uncensored-Heretic',
      efforts: [],
    },
  ],
  efforts: [],
  requires_model: true,
};

const chat: Chat = {
  id: 'chat-long-title',
  title: TITLE,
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

async function mockChat(page: Page): Promise<void> {
  const providers: ChatProviders = {
    default: selfHosted,
    selected: { ...selfHosted, model: MODEL },
    providers: [selfHosted],
    cli: false,
  };
  const opened = { ...chat, context: null, messages: [] };

  await routeApi(page, /\/api\/models(\?|$)/, (route) => route.fulfill({ json: { models: [] } }));
  await routeApi(page, /\/api\/projects(\?|$)/, (route) =>
    route.fulfill({ json: { projects: mockProjects } })
  );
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
    if (action === 'messages') return route.fulfill({ json: { messages: [] } });
    if (action) return route.fulfill({ status: 404, json: { error: 'Not mocked' } });
    return route.fulfill({ json: { chat: opened } });
  });
}

async function box(locator: Locator) {
  const bounds = await locator.boundingBox();
  expect(bounds, 'the element is on screen').not.toBeNull();
  return bounds!;
}

test('the project chip never spills over the chips beside it', async ({ context, page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await blockServiceWorker(context);
  await installChatSocketMock(page);
  await mockCommonEndpoints(page);
  await mockChat(page);
  await setupAuth(page);

  await page.goto(`/chats?id=${chat.id}`);
  await expect(page.getByRole('heading', { name: TITLE })).toBeVisible();

  const info = page.locator('.chat-header-info');
  const project = page.getByTestId('chat-project-select');
  const settings = page.getByTestId('chat-settings');
  await expect(project).toBeVisible();
  await expect(settings).toBeVisible();

  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 720 });
    const around = await box(info);
    const chip = await box(project);
    const beside = await box(settings);

    expect(
      chip.x + chip.width,
      `at ${width}px the project chip ends inside the title area`
    ).toBeLessThanOrEqual(around.x + around.width + TOLERANCE);

    const sameRow = chip.y < beside.y + beside.height && beside.y < chip.y + chip.height;
    const apart =
      chip.x + chip.width <= beside.x + TOLERANCE || beside.x + beside.width <= chip.x + TOLERANCE;
    expect(
      !sameRow || apart,
      `at ${width}px the project chip and the model chip do not overlap`
    ).toBe(true);

    expect(
      await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth),
      `at ${width}px the page never scrolls sideways`
    ).toBe(true);
  }
});
