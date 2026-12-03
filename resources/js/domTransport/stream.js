import { decode } from '@msgpack/msgpack';

export const STREAM_FRAME = Object.freeze({ META: 0, PACKET: 1, END: 2, ERROR: 3 });

export class DomFrameParser {
    constructor({ maxFrameBytes = 73_728 } = {}) {
        if (!Number.isInteger(maxFrameBytes) || maxFrameBytes < 1) {
            throw new TypeError('maxFrameBytes must be a positive integer.');
        }

        this.maxFrameBytes = maxFrameBytes;
        this.buffer = new Uint8Array();
    }

    push(chunk) {
        if (!(chunk instanceof Uint8Array)) throw new TypeError('DOM stream chunk must be Uint8Array.');

        this.buffer = concatenate(this.buffer, chunk);
        const frames = [];

        while (this.buffer.byteLength >= 4) {
            const length = new DataView(this.buffer.buffer, this.buffer.byteOffset, 4).getUint32(0, false);

            if (length < 1 || length > this.maxFrameBytes) {
                throw new RangeError(`DOM stream frame length ${length} is unsafe.`);
            }
            if (this.buffer.byteLength < length + 4) break;

            frames.push(decode(this.buffer.subarray(4, length + 4)));
            this.buffer = this.buffer.slice(length + 4);
        }

        return frames;
    }

    finish() {
        if (this.buffer.byteLength !== 0) throw new TypeError('DOM stream ended with an incomplete frame.');
    }
}

export class DomStreamSession {
    constructor({ version = 1, maxPackets = 100, maxDecodedBytes = 65_536 } = {}) {
        if (!Number.isInteger(maxPackets) || maxPackets < 1 || !Number.isInteger(maxDecodedBytes) || maxDecodedBytes < 1) {
            throw new TypeError('DOM stream session limits must be positive integers.');
        }

        this.version = version;
        this.maxPackets = maxPackets;
        this.maxDecodedBytes = maxDecodedBytes;
        this.meta = null;
        this.receivedPackets = 0;
        this.receivedItems = 0;
        this.ended = false;
        this.crc = new Crc32();
    }

    accept(frame) {
        if (!Array.isArray(frame) || !Number.isInteger(frame[0])) {
            throw new TypeError('Invalid DOM stream frame.');
        }
        if (frame[0] === STREAM_FRAME.ERROR) {
            throw new DomStreamRemoteError(String(frame[2] ?? 'Catalog stream failed.'), String(frame[1] ?? ''));
        }
        if (frame[0] === STREAM_FRAME.META) return this.acceptMeta(frame);
        if (frame[0] === STREAM_FRAME.PACKET) return this.acceptPacket(frame);
        if (frame[0] === STREAM_FRAME.END) return this.acceptEnd(frame);

        throw new TypeError(`Unknown DOM stream frame type: ${frame[0]}.`);
    }

    finish() {
        if (!this.ended) throw new TypeError('DOM stream ended before END frame.');
    }

    acceptMeta(frame) {
        if (this.meta !== null || this.ended) throw new TypeError('Duplicate or late DOM stream META frame.');
        const [, version, requestId, totalItems, packetCount, algorithm] = frame;

        if (version !== this.version) throw new TypeError(`Unsupported DOM stream version: ${version}.`);
        if (typeof requestId !== 'string' || requestId === '') throw new TypeError('Missing DOM stream request id.');
        if (!isUnsignedInteger(totalItems) || !isUnsignedInteger(packetCount)) {
            throw new TypeError('Invalid DOM stream META counts.');
        }
        if (packetCount > this.maxPackets) throw new RangeError('DOM stream packet count exceeds safety limit.');

        this.meta = { requestId, totalItems, packetCount, algorithm: String(algorithm) };

        return { type: 'meta', ...this.meta };
    }

    acceptPacket(frame) {
        if (this.meta === null || this.ended) throw new TypeError('DOM stream PACKET arrived outside active stream.');
        const [, sequence, totalPackets, containerId, firstItem, itemCount, encoding, sourceBytes, payloadBytes, payload] = frame;

        if (sequence !== this.receivedPackets) throw new TypeError(`DOM stream packet out of order: ${sequence}.`);
        if (totalPackets !== this.meta.packetCount) throw new TypeError('DOM stream packet total changed.');
        if (typeof containerId !== 'string' || containerId === '') throw new TypeError('Missing DOM stream container id.');
        if (!isUnsignedInteger(firstItem) || !isUnsignedInteger(itemCount) || itemCount < 1) {
            throw new TypeError('Invalid DOM stream packet item range.');
        }
        if (firstItem !== this.receivedItems || firstItem + itemCount > this.meta.totalItems) {
            throw new TypeError('DOM stream packet item range is discontinuous.');
        }
        if (!['identity', 'gzip'].includes(encoding)) throw new TypeError(`Unsupported DOM packet encoding: ${encoding}.`);
        if (!isUnsignedInteger(sourceBytes) || !isUnsignedInteger(payloadBytes)) {
            throw new TypeError('Invalid DOM stream packet byte counts.');
        }
        if (sourceBytes > this.maxDecodedBytes) throw new RangeError('Decoded DOM packet exceeds safety limit.');
        if (!(payload instanceof Uint8Array) || payload.byteLength !== payloadBytes) {
            throw new TypeError('DOM stream packet payload length mismatch.');
        }

        this.receivedPackets++;
        this.receivedItems += itemCount;
        this.crc.update(payload);

        return { type: 'packet', sequence, totalPackets, containerId, firstItem, itemCount, encoding, sourceBytes, payloadBytes, payload };
    }

    acceptEnd(frame) {
        if (this.meta === null || this.ended) throw new TypeError('DOM stream END arrived outside active stream.');
        const [, receivedPackets, checksum, elapsedMilliseconds] = frame;

        if (receivedPackets !== this.receivedPackets || receivedPackets !== this.meta.packetCount) {
            throw new TypeError('DOM stream ended with missing packets.');
        }
        if (this.receivedItems !== this.meta.totalItems) throw new TypeError('DOM stream ended with missing items.');
        if (checksum !== this.crc.digest()) throw new TypeError('DOM stream checksum mismatch.');
        if (typeof elapsedMilliseconds !== 'number' || elapsedMilliseconds < 0) {
            throw new TypeError('Invalid DOM stream elapsed time.');
        }

        this.ended = true;

        return { type: 'end', receivedPackets, checksum, elapsedMilliseconds };
    }
}

export class DomStreamRemoteError extends Error {
    constructor(message, requestId) {
        super(message);
        this.name = 'DomStreamRemoteError';
        this.requestId = requestId;
    }
}

export async function decodePacketHtml(packet) {
    let bytes = packet.payload;

    if (packet.encoding === 'gzip') {
        if (typeof DecompressionStream !== 'function') {
            throw new TypeError('This browser does not support gzip DecompressionStream.');
        }

        const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'));
        bytes = new Uint8Array(await new Response(stream).arrayBuffer());
    }

    if (bytes.byteLength !== packet.sourceBytes) throw new TypeError('Decoded DOM packet length mismatch.');

    return new TextDecoder('utf-8', { fatal: true }).decode(bytes);
}

export class Crc32 {
    constructor() {
        this.value = 0xffffffff;
    }

    update(bytes) {
        for (const byte of bytes) {
            this.value = CRC_TABLE[(this.value ^ byte) & 0xff] ^ (this.value >>> 8);
        }
    }

    digest() {
        return ((this.value ^ 0xffffffff) >>> 0).toString(16).padStart(8, '0');
    }
}

const CRC_TABLE = new Uint32Array(256);
for (let index = 0; index < 256; index++) {
    let value = index;
    for (let bit = 0; bit < 8; bit++) value = (value & 1) ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
    CRC_TABLE[index] = value >>> 0;
}

function concatenate(left, right) {
    if (left.byteLength === 0) return right.slice();
    const merged = new Uint8Array(left.byteLength + right.byteLength);
    merged.set(left);
    merged.set(right, left.byteLength);

    return merged;
}

function isUnsignedInteger(value) {
    return Number.isInteger(value) && value >= 0;
}
