<script setup lang="ts">
import {
    ArrowDownIcon,
    ArrowUpIcon,
    FileTextIcon,
    FileUpIcon,
    LinkIcon,
    PencilIcon,
    PlayIcon,
    PlusIcon,
    PresentationIcon,
    TextIcon,
    Trash2Icon,
} from '@lucide/vue';

import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { lmsRoutes } from '../api/lms';
import { formatBytes, hasFile, kindLabels, webLink } from '../schemas/lms';
import type { Chapter, Lesson } from '../types/lms';

/** The chapters and lessons of one version; changing them is offered for a draft alone. */
defineProps<{ chapters: Chapter[]; editable?: boolean; busy?: boolean }>();

defineEmits<{
    addLesson: [chapter: number];
    renameChapter: [chapter: Chapter];
    removeChapter: [chapter: Chapter];
    moveChapter: [chapter: number, up: boolean];
    changeLesson: [lesson: Lesson];
    replaceFile: [lesson: Lesson];
    removeLesson: [lesson: Lesson];
    moveLesson: [lesson: number, up: boolean];
}>();

const icons = { video: PlayIcon, pdf: FileTextIcon, presentation: PresentationIcon, link: LinkIcon, text: TextIcon };
</script>

<template>
    <div class="flex flex-col gap-4">
        <p v-if="!chapters.length" class="text-sm text-muted-foreground">Belum ada bab.</p>
        <Card v-for="(chapter, at) in chapters" :key="chapter.id">
            <CardHeader class="flex flex-row flex-wrap items-center justify-between gap-2">
                <CardTitle class="min-w-0 break-words">{{ at + 1 }}. {{ chapter.title }}</CardTitle>
                <div v-if="editable" class="flex flex-wrap gap-1">
                    <Button
                        size="icon-sm"
                        variant="ghost"
                        :disabled="busy || at === 0"
                        :aria-label="`Naikkan bab ${chapter.title}`"
                        @click="$emit('moveChapter', chapter.id, true)"
                    >
                        <ArrowUpIcon />
                    </Button>
                    <Button
                        size="icon-sm"
                        variant="ghost"
                        :disabled="busy || at === chapters.length - 1"
                        :aria-label="`Turunkan bab ${chapter.title}`"
                        @click="$emit('moveChapter', chapter.id, false)"
                    >
                        <ArrowDownIcon />
                    </Button>
                    <Button
                        size="icon-sm"
                        variant="ghost"
                        :aria-label="`Ubah bab ${chapter.title}`"
                        @click="$emit('renameChapter', chapter)"
                    >
                        <PencilIcon />
                    </Button>
                    <Button
                        size="icon-sm"
                        variant="ghost"
                        :aria-label="`Hapus bab ${chapter.title}`"
                        @click="$emit('removeChapter', chapter)"
                    >
                        <Trash2Icon />
                    </Button>
                </div>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <p v-if="!chapter.lessons.length" class="text-sm text-muted-foreground">Belum ada materi.</p>
                <ul v-else class="divide-y">
                    <li
                        v-for="(lesson, place) in chapter.lessons"
                        :key="lesson.id"
                        class="flex flex-wrap items-center justify-between gap-2 py-2 first:pt-0 last:pb-0"
                    >
                        <div class="flex min-w-0 flex-1 basis-56 items-start gap-3">
                            <component
                                :is="icons[lesson.kind]"
                                aria-hidden="true"
                                class="mt-0.5 size-4 shrink-0 text-muted-foreground"
                            />
                            <div class="min-w-0">
                                <p class="font-medium break-words">{{ lesson.title }}</p>
                                <p class="text-sm break-words text-muted-foreground">
                                    {{ kindLabels[lesson.kind] }}
                                    <template v-if="lesson.file">
                                        ·
                                        <a :href="lmsRoutes.lessonFile(lesson.id)" class="underline">
                                            {{ lesson.file.name }}
                                        </a>
                                        ({{ formatBytes(lesson.file.size) }})
                                    </template>
                                    <template v-else-if="webLink(lesson.url)">
                                        ·
                                        <a
                                            :href="webLink(lesson.url) ?? undefined"
                                            target="_blank"
                                            rel="noopener noreferrer"
                                            class="break-all underline"
                                        >
                                            {{ lesson.url }}
                                        </a>
                                    </template>
                                </p>
                            </div>
                        </div>
                        <div v-if="editable" class="flex flex-wrap gap-1">
                            <Button
                                size="icon-sm"
                                variant="ghost"
                                :disabled="busy || place === 0"
                                :aria-label="`Naikkan ${lesson.title}`"
                                @click="$emit('moveLesson', lesson.id, true)"
                            >
                                <ArrowUpIcon />
                            </Button>
                            <Button
                                size="icon-sm"
                                variant="ghost"
                                :disabled="busy || place === chapter.lessons.length - 1"
                                :aria-label="`Turunkan ${lesson.title}`"
                                @click="$emit('moveLesson', lesson.id, false)"
                            >
                                <ArrowDownIcon />
                            </Button>
                            <Button
                                size="icon-sm"
                                variant="ghost"
                                :aria-label="`Ubah ${lesson.title}`"
                                @click="$emit('changeLesson', lesson)"
                            >
                                <PencilIcon />
                            </Button>
                            <Button
                                v-if="hasFile(lesson.kind)"
                                size="icon-sm"
                                variant="ghost"
                                :aria-label="`Ganti berkas ${lesson.title}`"
                                @click="$emit('replaceFile', lesson)"
                            >
                                <FileUpIcon />
                            </Button>
                            <Button
                                size="icon-sm"
                                variant="ghost"
                                :aria-label="`Hapus ${lesson.title}`"
                                @click="$emit('removeLesson', lesson)"
                            >
                                <Trash2Icon />
                            </Button>
                        </div>
                    </li>
                </ul>
                <Button
                    v-if="editable"
                    variant="outline"
                    size="sm"
                    class="self-start"
                    @click="$emit('addLesson', chapter.id)"
                >
                    <PlusIcon aria-hidden="true" />
                    Tambah materi
                </Button>
            </CardContent>
        </Card>
    </div>
</template>
