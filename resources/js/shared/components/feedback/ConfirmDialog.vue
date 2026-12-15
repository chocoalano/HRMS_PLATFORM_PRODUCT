<script setup lang="ts">
import {
    AlertDialog,
    AlertDialogCancel,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogFooter,
    AlertDialogHeader,
    AlertDialogTitle,
    AlertDialogTrigger,
} from '@/shared/components/ui/alert-dialog';
import { Button } from '@/shared/components/ui/button';
import { Spinner } from '@/shared/components/ui/spinner';

withDefaults(
    defineProps<{
        title: string;
        description: string;
        /** Says what happens, such as "Hapus karyawan". */
        confirmLabel: string;
        processing?: boolean;
        destructive?: boolean;
    }>(),
    { processing: false, destructive: false },
);

const open = defineModel<boolean>('open', { default: false });

defineEmits<{ confirm: [] }>();
</script>

<template>
    <AlertDialog v-model:open="open">
        <AlertDialogTrigger v-if="$slots.trigger" as-child>
            <slot name="trigger" />
        </AlertDialogTrigger>
        <!-- Focus starts on "Batal", so Enter never confirms by accident. -->
        <AlertDialogContent>
            <AlertDialogHeader>
                <AlertDialogTitle>{{ title }}</AlertDialogTitle>
                <AlertDialogDescription>{{ description }}</AlertDialogDescription>
            </AlertDialogHeader>
            <!-- What has to be filled in before confirming, such as a reason. -->
            <slot />
            <AlertDialogFooter>
                <AlertDialogCancel :disabled="processing">Batal</AlertDialogCancel>
                <!-- A plain button: the dialog stays open until the server has answered. -->
                <Button
                    :variant="destructive ? 'destructive' : 'default'"
                    :disabled="processing"
                    :aria-busy="processing"
                    @click="$emit('confirm')"
                >
                    <Spinner v-if="processing" />
                    {{ confirmLabel }}
                </Button>
            </AlertDialogFooter>
        </AlertDialogContent>
    </AlertDialog>
</template>
