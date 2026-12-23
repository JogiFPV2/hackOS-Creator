import type { HardwareProfile, UsbLiveController, UsbLivePort, UsbMapSelection } from '../bridge/types';

/** macOS uses at most this many ports per controller. */
export const PORT_LIMIT = 15;

/** Connector types offered in the mapper (AppleUSB `UsbConnector` values). */
export const CONNECTORS = [0, 3, 8, 9, 10, 255] as const;

export interface PortChoice {
  keep?: boolean;
  connector?: number;
}

export interface MapperState {
  /** Ports that had a device at least once while the mapper was open. */
  seen: Record<string, true>;
  /** What the user set by hand. */
  choices: Record<string, PortChoice>;
}

export const EMPTY_MAPPER: MapperState = { seen: {}, choices: {} };

export const portKey = (controller: UsbLiveController, index: number) => `${controller.id}#${index}`;

/** Remember every port that has a device now. Returns the same object when nothing is new. */
export function noteConnected(state: MapperState, controllers: readonly UsbLiveController[]): MapperState {
  const fresh = controllers.flatMap((c) =>
    c.ports.filter((p) => p.connected).map((p) => portKey(c, p.index)),
  ).filter((key) => !state.seen[key]);
  if (fresh.length === 0) return state;
  return { ...state, seen: { ...state.seen, ...Object.fromEntries(fresh.map((key) => [key, true as const])) } };
}

/** A port is kept when it, or the other half of the same connector, had a device. */
export function isKept(state: MapperState, controller: UsbLiveController, port: UsbLivePort): boolean {
  const key = portKey(controller, port.index);
  const byHand = state.choices[key]?.keep;
  if (byHand !== undefined) return byHand;
  return Boolean(state.seen[key] || (port.companion !== null && state.seen[portKey(controller, port.companion)]));
}

export function connectorOf(state: MapperState, controller: UsbLiveController, port: UsbLivePort): number {
  return (
    state.choices[portKey(controller, port.index)]?.connector ??
    port.connector ??
    (port.speedClass === 'usb3' || port.companion !== null ? 3 : 0)
  );
}

export function setChoice(state: MapperState, key: string, choice: PortChoice): MapperState {
  return { ...state, choices: { ...state.choices, [key]: { ...state.choices[key], ...choice } } };
}

/** Both halves of one physical connector always have the same type. */
export function setConnector(
  state: MapperState,
  controller: UsbLiveController,
  port: UsbLivePort,
  connector: number,
): MapperState {
  const next = setChoice(state, portKey(controller, port.index), { connector });
  return port.companion === null ? next : setChoice(next, portKey(controller, port.companion), { connector });
}

export function keptCount(state: MapperState, controller: UsbLiveController): number {
  return controller.ports.filter((p) => isKept(state, controller, p)).length;
}

export function toSelection(state: MapperState, controllers: readonly UsbLiveController[]): UsbMapSelection[] {
  return controllers.map(({ vendorId, deviceId, bus, device, function: fn, xhci, ...controller }, i) => ({
    vendorId,
    deviceId,
    bus,
    device,
    function: fn,
    xhci,
    ports: controller.ports
      .filter((p) => isKept(state, controllers[i], p))
      .map((p) => ({ index: p.index, speedClass: p.speedClass, connector: connectorOf(state, controllers[i], p) })),
  }));
}

/** The map only fits the PC it was made on, so the profile must come from a scan, not from a file. */
export function isProfileOfThisPc(profile: HardwareProfile): boolean {
  return profile.source === 'scan';
}
