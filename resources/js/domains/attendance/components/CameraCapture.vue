<script setup lang="ts">
import { CameraIcon, RotateCcwIcon } from '@lucide/vue';
import { nextTick, onBeforeUnmount, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';

/** A selfie taken now, from the camera only: there is no way to pick an older picture. */
const emit = defineEmits<{ taken: [file: File | null] }>();

const video = ref<HTMLVideoElement | null>(null);
const stream = ref<MediaStream | null>(null);
const preview = ref<string | null>(null);
const trouble = ref<string | null>(null);

/** The longest side of the picture sent, which keeps it small on any phone. */
const LONGEST_SIDE = 720;

function stop() {
    stream.value?.getTracks().forEach((track) => track.stop());
    stream.value = null;
}

function forget() {
    if (preview.value) {
        URL.revokeObjectURL(preview.value);
        preview.value = null;
    }
}

async function start() {
    trouble.value = null;
    forget();
    emit('taken', null);
    if (!navigator.mediaDevices?.getUserMedia) {
        trouble.value = 'Kamera hanya bisa dipakai lewat alamat HTTPS atau localhost.';
        return;
    }
    try {
        stream.value = await navigator.mediaDevices.getUserMedia({ video: { facingMode: 'user' }, audio: false });
    } catch {
        trouble.value = 'Kamera belum bisa dibuka. Izinkan kamera untuk situs ini lalu coba lagi.';
        return;
    }
    await nextTick();
    if (video.value) {
        video.value.srcObject = stream.value;
        await video.value.play();
    }
}

function snap() {
    const source = video.value;
    if (!source?.videoWidth) {
        return;
    }
    const scale = Math.min(1, LONGEST_SIDE / Math.max(source.videoWidth, source.videoHeight));
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(source.videoWidth * scale);
    canvas.height = Math.round(source.videoHeight * scale);
    canvas.getContext('2d')?.drawImage(source, 0, 0, canvas.width, canvas.height);
    canvas.toBlob(
        (blob) => {
            if (!blob) {
                return;
            }
            stop();
            preview.value = URL.createObjectURL(blob);
            emit('taken', new File([blob], 'selfie.jpg', { type: 'image/jpeg' }));
        },
        'image/jpeg',
        0.85,
    );
}

function clear() {
    stop();
    forget();
}

defineExpose({ clear });
onBeforeUnmount(clear);
</script>

<template>
    <div class="flex flex-col items-start gap-3">
        <Notice v-if="trouble" tone="danger">{{ trouble }}</Notice>

        <video
            v-if="stream"
            ref="video"
            muted
            playsinline
            aria-label="Pratinjau kamera"
            class="aspect-4/3 w-full max-w-sm -scale-x-100 rounded-lg bg-muted object-cover"
        />
        <img
            v-else-if="preview"
            :src="preview"
            alt="Foto yang akan dikirim"
            class="aspect-4/3 w-full max-w-sm rounded-lg object-cover"
        />

        <Button v-if="stream" type="button" @click="snap">
            <CameraIcon aria-hidden="true" />
            Ambil foto
        </Button>
        <Button v-else type="button" variant="outline" @click="start">
            <RotateCcwIcon v-if="preview" aria-hidden="true" />
            <CameraIcon v-else aria-hidden="true" />
            {{ preview ? 'Ulangi foto' : 'Buka kamera' }}
        </Button>
    </div>
</template>
