<script setup lang="ts">
import { DownloadIcon, ExternalLinkIcon } from '@lucide/vue';
import { useTemplateRef } from 'vue';

import { Button } from '@/shared/components/ui/button';
import { lmsRoutes } from '../api/lms';
import { formatBytes, webLink } from '../schemas/lms';
import type { Lesson } from '../types/lms';
import PdfPreview from './PdfPreview.vue';

/** What a lesson holds. Text is shown as text: nothing in it is read as markup. */
defineProps<{ lesson: Lesson }>();

const video = useTemplateRef<HTMLVideoElement>('video');

defineExpose({ playing: () => Boolean(video.value && !video.value.paused && !video.value.ended) });
</script>

<template>
    <video
        v-if="lesson.kind === 'video'"
        :key="lesson.id"
        ref="video"
        controls
        playsinline
        preload="metadata"
        class="aspect-video w-full rounded-lg bg-black"
        :src="lmsRoutes.lessonFile(lesson.id)"
    />
    <PdfPreview v-else-if="lesson.kind === 'pdf'" :url="lmsRoutes.lessonFile(lesson.id)" :title="lesson.title" />
    <div v-else-if="lesson.kind === 'presentation'" class="flex flex-col items-start gap-2">
        <p class="text-sm text-muted-foreground">
            {{ lesson.file?.name }} · {{ formatBytes(lesson.file?.size ?? 0) }}. Unduh lalu buka di aplikasi presentasi.
        </p>
        <Button as="a" :href="lmsRoutes.lessonFile(lesson.id)">
            <DownloadIcon aria-hidden="true" />
            Unduh presentasi
        </Button>
    </div>
    <div v-else-if="lesson.kind === 'link'" class="flex flex-col items-start gap-2">
        <p class="text-sm break-all text-muted-foreground">{{ lesson.url }}</p>
        <Button
            v-if="webLink(lesson.url)"
            as="a"
            :href="webLink(lesson.url) ?? undefined"
            target="_blank"
            rel="noopener noreferrer"
        >
            <ExternalLinkIcon aria-hidden="true" />
            Buka tautan
        </Button>
    </div>
    <div v-else class="max-w-prose break-words whitespace-pre-line">{{ lesson.body }}</div>
</template>
