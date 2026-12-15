<script setup lang="ts">
import { MonitorIcon, MoonIcon, SunIcon } from '@lucide/vue';
import type { HTMLAttributes } from 'vue';

import { Button } from '@/shared/components/ui/button';
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuTrigger,
} from '@/shared/components/ui/dropdown-menu';
import { useTheme } from '@/shared/composables/useTheme';

const props = defineProps<{ class?: HTMLAttributes['class'] }>();

const { theme, choose } = useTheme();
</script>

<template>
    <DropdownMenu>
        <DropdownMenuTrigger as-child>
            <Button variant="ghost" size="icon" aria-label="Tema tampilan" :class="props.class">
                <SunIcon aria-hidden="true" class="dark:hidden" />
                <MoonIcon aria-hidden="true" class="hidden dark:block" />
            </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" class="w-40">
            <DropdownMenuRadioGroup :model-value="theme" @update:model-value="choose">
                <DropdownMenuRadioItem value="light"> <SunIcon aria-hidden="true" /> Terang </DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="dark"> <MoonIcon aria-hidden="true" /> Gelap </DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="system">
                    <MonitorIcon aria-hidden="true" /> Ikuti sistem
                </DropdownMenuRadioItem>
            </DropdownMenuRadioGroup>
        </DropdownMenuContent>
    </DropdownMenu>
</template>
