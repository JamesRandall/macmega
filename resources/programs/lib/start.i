; What every one of these starts with: the vectors and header a cartridge has
; to have, the machine set up from nothing, and what happens at each vertical
; blank.
;
; A program has `Main` to begin at; `Blank` for whatever has to be done while
; nothing's being drawn, and `Line` for the line interrupt, both of which can
; use d0 to d2 and a0 to a2; and a macro called NAME with its name in.

VDP_DATA equ    $C00000
VDP_CTRL equ    $C00004
PSG     equ     $C00011
PAD1_DATA equ   $A10003
PAD1_CTRL equ   $A10009
VERSION equ     $A10001
TMSS    equ     $A14000
Z80_BUSREQ equ  $A11100
Z80_RESET equ   $A11200

; Where things are in video memory. The tiles from 0 are the letters, space to Z.
PLANE_A equ     $C000
PLANE_B equ     $E000
SPRITES equ     $F000
SCROLL  equ     $F400
TILES   equ     64              ; the first of a program's own
WIDE    equ     128             ; bytes from one row of a plane to the next

PAD_UP  equ     0
PAD_DOWN equ    1
PAD_LEFT equ    2
PAD_RIGHT equ   3
PAD_B   equ     4
PAD_C   equ     5
PAD_A   equ     6
PAD_START equ   7

        rsset   $FF0000
Sprites rs.b    640             ; the list as it'll be next frame: 80 of 8 bytes
Across  rs.l    224             ; how far each line is moved: plane A, and plane B
Down    rs.l    1               ; and how far down they both are
Frame   rs.l    1               ; goes up by 1, every frame
EffectAt rs.l   1               ; what the PSG's doing
Seed    rs.l    1
Ready   rs.w    1               ; the picture's ready to be changed
Pad     rs.b    1               ; what's held
Pressed rs.b    1               ; what's just been pressed
Mine    rs.b    0               ; a program's own, from here

; Tells the VDP where the next data's going.
VRAM    macro
        move.l  #$40000000+(((\1)&$3FFF)<<16)+((\1)>>14),VDP_CTRL
        endm
CRAM    macro
        move.l  #$C0000000+((\1)<<16),VDP_CTRL
        endm

        org     0
        dc.l    $FFFE00,Start
        dcb.l   22,Wrong
        dc.l    Ignore,Ignore,Ignore,Ignore,LineInt,Ignore,BlankInt,Ignore
        dcb.l   32,Ignore

        dc.b    'SEGA MEGA DRIVE '
        dc.b    'MACMEGA 2026.DEC'
Name1:  NAME
        dcb.b   Name1+48-*,' '
Name2:  NAME
        dcb.b   Name2+48-*,' '
        dc.b    'GM 00000000-00'
        dc.w    0               ; the sum: worked out for us
        dc.b    'J6              '
        dc.l    0,0             ; how far the cartridge goes: that too
        dc.l    $FF0000,$FFFFFF
        ifd     SAVES
        dc.b    'RA',$F8,$20
        dc.l    $200001,$200000+SAVES*2-1
        else
        dcb.b   12,' '
        endc
        dcb.b   52,' '
        dc.b    'JUE             '

Wrong:  bra.s   Wrong
Ignore: rte

Start:  move.w  #$2700,sr
        move.b  VERSION,d0      ; a later machine wants to be asked nicely
        and.b   #15,d0
        beq.s   .old
        move.l  #'SEGA',TMSS
.old:   lea     $FF0000,a0      ; nothing in memory
        move.w  #$3FFF,d0
.clear: clr.l   (a0)+
        dbf     d0,.clear
        lea     VDP_CTRL,a1
        lea     Setup(pc),a0
        moveq   #SetupEnd-Setup-1,d1
        move.w  #$8000,d0
.reg:   move.b  (a0)+,d0
        move.w  d0,(a1)
        add.w   #$100,d0
        dbf     d1,.reg
        VRAM    0
        move.w  #$3FFF,d0
.video: move.l  #0,VDP_DATA
        dbf     d0,.video
        move.l  #$40000010,(a1)
        moveq   #19,d0
.down:  move.l  #0,VDP_DATA
        dbf     d0,.down
        move.b  #$40,PAD1_CTRL
        move.b  #$40,PAD1_DATA
        move.l  #$12345678,Seed
        VRAM    0
        lea     Font,a0
        move.w  #FontEnd-Font,d0
        bsr     Copy
        bsr     StartSound
        bra     Main

; The VDP's registers, from 0.
Setup:  dc.b    $04,$34,PLANE_A>>10,0,PLANE_B>>13,SPRITES>>9,0,0
        dc.b    0,0,$FF,$03,$81,SCROLL>>10,0,2
        dc.b    $01,0,0
SetupEnd:
        even

; d0 bytes from a0 to wherever the VDP's been told: any number, as long as it's fours.
Copy:   lsr.l   #2,d0
.each:  move.l  (a0)+,VDP_DATA
        subq.l  #1,d0
        bne.s   .each
        rts

; d1 rows of d0 tiles from number d2 on, to a plane: a0's the command for the first.
Lay:    move.l  a0,VDP_CTRL
        move.w  d0,d3
        subq.w  #1,d3
.each:  move.w  d2,VDP_DATA
        addq.w  #1,d2
        dbf     d3,.each
        add.l   #WIDE<<16,a0
        subq.w  #1,d1
        bne.s   Lay
        rts

; The words at a0, up to a 0, to wherever the VDP's been told. d1 is what's added to each letter.
Print:  moveq   #0,d0
        move.b  (a0)+,d0
        beq.s   .done
        sub.w   #32,d0
        add.w   d1,d0
        move.w  d0,VDP_DATA
        bra.s   Print
.done:  rts

; Everything's in its place: the picture goes on.
Begin:  move.w  #1,Ready
        move.w  #$8174,VDP_CTRL
        move.w  #$2300,sr
; Waits for the next vertical blank, when what's been got ready is shown.
Wait:   move.w  #1,Ready
.wait:  tst.w   Ready
        bne.s   .wait
        rts

; A number that can't be guessed, in d0.
Random: move.l  Seed,d0
        add.l   d0,d0
        bcc.s   .low
        eor.l   #$04C11DB7,d0
.low:   move.l  d0,Seed
        rts

BlankInt:
        movem.l d0-d2/a0-a2,-(sp)
        addq.l  #1,Frame
        tst.w   Ready
        beq.s   .late
        move.w  #$100,Z80_BUSREQ ; (The Z80 keeps off while the VDP reads memory.)
        lea     VDP_CTRL,a1
        move.l  #$94019340,(a1) ; 320 words
        move.l  #$96009500+((Sprites>>1)&$FF)+(((Sprites>>9)&$FF)<<16),(a1)
        move.l  #$977F0000+((SPRITES&$3FFF)|$4000),(a1)
        move.w  #$80+(SPRITES>>14),(a1)
        move.l  #$940193C0,(a1) ; 448
        move.l  #$96009500+((Across>>1)&$FF)+(((Across>>9)&$FF)<<16),(a1)
        move.l  #$977F0000+((SCROLL&$3FFF)|$4000),(a1)
        move.w  #$80+(SCROLL>>14),(a1)
        move.l  #$40000010,(a1)
        move.l  Down,VDP_DATA
        move.w  #0,Z80_BUSREQ
        bsr     Blank
        bsr.s   ReadPad
        clr.w   Ready
.late:  bsr     PlayEffect
        movem.l (sp)+,d0-d2/a0-a2
        rte

LineInt:
        movem.l d0-d2/a0-a2,-(sp)
        bsr     Line
        movem.l (sp)+,d0-d2/a0-a2
        rte

; The pad answers with half its buttons at a time.
ReadPad:
        lea     PAD1_DATA,a0
        move.b  #$40,(a0)
        nop
        nop
        move.b  (a0),d0         ; C, B, and the directions
        move.b  #0,(a0)
        nop
        nop
        move.b  (a0),d1         ; Start and A
        move.b  #$40,(a0)
        and.b   #$3F,d0
        and.b   #$30,d1
        lsl.b   #2,d1
        or.b    d1,d0
        not.b   d0
        move.b  Pad,d1
        move.b  d0,Pad
        not.b   d1
        and.b   d0,d1
        move.b  d1,Pressed
        rts

        include "sound.i"
        include "font.i"
