import { act, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { UsbLiveController, UsbLivePort } from '../bridge/types';
import { profile } from './fixtures';

const api = vi.hoisted(() => ({ getUsbPorts: vi.fn(), createUsbMap: vi.fn() }));
vi.mock('../bridge/api', () => ({ api }));

import { UsbMapper } from '../components/efi/UsbMapper';
import { I18nProvider } from '../i18n';
import {
  EMPTY_MAPPER,
  connectorOf,
  isKept,
  keptCount,
  noteConnected,
  portKey,
  setChoice,
  setConnector,
  toSelection,
} from '../lib/usbMapper';
import { useHardware } from '../stores/hardware';

const port = (index: number, patch: Partial<UsbLivePort> = {}): UsbLivePort => ({
  index,
  speedClass: 'usb2',
  connector: null,
  userConnectable: true,
  companion: null,
  connected: false,
  deviceId: null,
  isHub: false,
  ...patch,
});

const controller = (ports: UsbLivePort[]): UsbLiveController => ({
  id: 'PCI\\VEN_8086&DEV_7AE0',
  name: 'Intel USB 3.20 xHCI',
  vendorId: '8086',
  deviceId: '7ae0',
  bus: 0,
  device: 20,
  function: 0,
  xhci: true,
  ports,
});

describe('port choices', () => {
  const hs = port(1, { companion: 17 });
  const ss = port(17, { speedClass: 'usb3', companion: 1, connected: true });
  const c = controller([hs, port(2), ss]);

  it('keeps a port and its companion after a device was seen, also once it is unplugged', () => {
    let state = noteConnected(EMPTY_MAPPER, [c]);
    expect([hs, c.ports[1], ss].map((p) => isKept(state, c, p))).toEqual([true, false, true]);
    const unplugged = controller(c.ports.map((p) => ({ ...p, connected: false })));
    expect(noteConnected(state, [unplugged])).toBe(state);
    state = setChoice(state, portKey(c, 1), { keep: false });
    expect(keptCount(state, c)).toBe(1);
  });

  it('guesses the connector and changes both halves together', () => {
    expect(connectorOf(EMPTY_MAPPER, c, hs)).toBe(3);
    expect(connectorOf(EMPTY_MAPPER, c, c.ports[1])).toBe(0);
    expect(connectorOf(EMPTY_MAPPER, c, port(14, { connector: 255 }))).toBe(255);
    const state = setConnector(noteConnected(EMPTY_MAPPER, [c]), c, ss, 9);
    expect(toSelection(state, [c])[0]).toMatchObject({
      vendorId: '8086',
      device: 20,
      ports: [
        { index: 1, speedClass: 'usb2', connector: 9 },
        { index: 17, speedClass: 'usb3', connector: 9 },
      ],
    });
  });
});

describe('USB mapper', () => {
  const onClose = vi.fn();
  const onCreate = vi.fn();
  const show = async () => {
    render(
      <I18nProvider initial="en">
        <UsbMapper open onClose={onClose} onCreate={onCreate} />
      </I18nProvider>,
    );
    await act(async () => vi.advanceTimersByTimeAsync(0));
  };

  beforeEach(() => {
    vi.useFakeTimers();
    [api.getUsbPorts, api.createUsbMap, onClose, onCreate].forEach((fn) => fn.mockReset());
    useHardware.getState().setProfile({ ...profile(), source: 'scan' }, null);
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('picks up a device plugged in later and creates the map', async () => {
    api.getUsbPorts.mockResolvedValueOnce([controller([port(1), port(2)])]);
    api.getUsbPorts.mockResolvedValue([controller([port(1), port(2, { connected: true, deviceId: '0951:1666' })])]);
    const map = { plist: '<plist/>', controllers: 1, ports: 1 };
    api.createUsbMap.mockResolvedValue(map);
    await show();
    const create = screen.getByRole('button', { name: 'Create map' });
    expect(create).toBeDisabled();
    await act(async () => vi.advanceTimersByTimeAsync(1000));
    const box = screen.getByRole('checkbox', { name: /Port 2/ });
    expect(box).toBeChecked();
    expect(within(box.closest('li')!).getByText('0951:1666')).toBeInTheDocument();
    await act(async () => fireEvent.click(create));
    expect(api.createUsbMap.mock.calls[0][0][0].ports).toEqual([{ index: 2, speedClass: 'usb2', connector: 0 }]);
    expect(onCreate).toHaveBeenCalledWith(map);
    expect(onClose).toHaveBeenCalled();
  });

  it('refuses more than 15 ports on a controller', async () => {
    api.getUsbPorts.mockResolvedValue([
      controller(Array.from({ length: 16 }, (_, i) => port(i + 1, { connected: true }))),
    ]);
    await show();
    expect(screen.getByText('Keep at most 15 ports on this controller.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Create map' })).toBeDisabled();
    fireEvent.click(screen.getByRole('checkbox', { name: /Port 16/ }));
    expect(screen.getByRole('button', { name: 'Create map' })).toBeEnabled();
  });

  it('does not map ports for a profile opened from a file', async () => {
    useHardware.getState().setProfile({ ...profile(), source: 'imported' }, null);
    api.getUsbPorts.mockResolvedValue([controller([port(1, { connected: true })])]);
    await show();
    expect(screen.getByText('This profile does not come from a scan of this PC')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Create map' })).toBeDisabled();
  });

  it('shows a read error and recovers on the next read', async () => {
    api.getUsbPorts.mockRejectedValueOnce({ code: 'SCAN_USB', message: 'USB hubs could not be enumerated' });
    api.getUsbPorts.mockResolvedValue([controller([port(1)])]);
    await show();
    expect(screen.getByText('USB hubs could not be enumerated')).toBeInTheDocument();
    await act(async () => vi.advanceTimersByTimeAsync(1000));
    expect(screen.queryByText('USB hubs could not be enumerated')).not.toBeInTheDocument();
  });
});
