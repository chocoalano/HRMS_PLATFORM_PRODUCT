<script setup lang="ts">
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { Input } from '@/shared/components/ui/input';
import { Spinner } from '@/shared/components/ui/spinner';
import type { useChapterForm } from '../composables/useLessonForms';

const props = defineProps<{ editor: ReturnType<typeof useChapterForm> }>();
const { form, editing, chapter, save } = props.editor;
</script>

<template>
    <Dialog v-model:open="editing">
        <DialogContent class="sm:max-w-md">
            <DialogHeader>
                <DialogTitle>{{ chapter === null ? 'Bab baru' : 'Ubah bab' }}</DialogTitle>
                <DialogDescription>Bab mengelompokkan materi dalam urutan belajar.</DialogDescription>
            </DialogHeader>
            <Notice v-if="(form.errors as Record<string, string>).status" tone="danger">
                {{ (form.errors as Record<string, string>).status }}
            </Notice>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="save">
                <FormField id="chapter-title" v-slot="field" label="Judul bab" required :error="form.errors.title">
                    <Input
                        id="chapter-title"
                        v-model="form.title"
                        maxlength="150"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="button" variant="ghost" @click="editing = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
